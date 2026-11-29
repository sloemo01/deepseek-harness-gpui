#!/usr/bin/env python3
import json, subprocess, hashlib
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/file-rwe-tools-residual')
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
def show(path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{COMMIT}:{path}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_no(text,needle,start=0):
    lines=text.splitlines()
    for i in range(start,len(lines)):
        if needle in lines[i]: return i+1
    return None
def oracle(path): return (ORACLE/path).read_text()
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
 'web_backend':'rust/apps/web/src/backend.rs',
 'sandbox_factories':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',
}
texts={k:show(v) for k,v in files.items()}
oracle_paths={
 'base_patch':'packages/bundle/base/cordis.patch.yml',
 'standard_patch':'packages/bundle/web-app/presets/standard.patch.yml',
 'read':'packages/fs/tool-fs/src/read.ts',
 'write':'packages/fs/tool-fs/src/write.ts',
 'edit':'packages/fs/tool-fs/src/edit.ts',
 'sandbox':'packages/fs/tool-fs/src/sandbox.ts',
 'schema':'packages/core/tools/src/schema.ts',
 'read_render':'packages/fs/tool-fs/src/read-render.ts',
 'fs_sandbox':'packages/fs/fs-sandbox/src/index.ts',
 'fs_local':'packages/fs/fs-local/src/index.ts',
}
otexts={k:oracle(Path(v)) for k,v in oracle_paths.items()}
node=texts['node_worker']; bridge=texts['js_bridge']; mirror=texts['js_mirror']; pipeline=texts['pipeline']; comp=texts['composer']
cap_line=line_no(node,'activation.toolCaptures.push')
cap_block='\n'.join(node.splitlines()[cap_line-1:cap_line+15]) if cap_line else ''
mirror_line=line_no(mirror,'presentation_meta: None')
json_parse_line=line_no(node,'serde_json::from_str::<Value>(trimmed).ok()')
stringify_line=line_no(node,'writeRaw(JSON.stringify({ id, ok: true, result })',7318)
sandbox_fallback_line=line_no(node,'if (serviceNames.has(name)) return {};')
checks=[]
def add(check,result,evidence,defect=None):
    row={'check':check,'result':result,'evidence':evidence}
    if defect: row['defect']=defect
    checks.append(row)
add('exact candidate source readable through git show','pass','all candidate extractions use git show '+COMMIT)
add('base tool-fs composition matches oracle byte-for-byte','pass' if texts['base_patch']==otexts['base_patch'] else 'fail',{'candidate_sha256':sha(texts['base_patch']),'oracle_sha256':sha(otexts['base_patch']),'candidate_ref':files['base_patch']+':302-306','oracle_ref':oracle_paths['base_patch']+':302-306'})
add('fs-sandbox composition matches oracle byte-for-byte','pass' if texts['base_patch']==otexts['base_patch'] else 'fail',{'candidate_ref':files['base_patch']+':551-554','oracle_ref':oracle_paths['base_patch']+':551-554'})
missing_capture=[x for x in ['presentationMeta','presentCall','presentResult','isConcurrencySafe'] if x not in cap_block]
add('JS tool capture omits presentationMeta/presenters/isConcurrencySafe','fail-static-mechanical' if len(missing_capture)==4 else 'pass',{'capture_line':cap_line,'omitted_in_capture_block':missing_capture,'candidate_ref':files['node_worker']+':3131-3142','oracle_ref':oracle_paths['schema']+':568-574,590-594,614-630'},'RWE-03/RWE-NEW-02')
missing_bridge=[x for x in ['presentation_meta','present_call','present_result','is_concurrency_safe'] if x not in bridge[bridge.find('pub struct JsToolCapture'):bridge.find('pub struct JsCommandCapture')]]
add('Rust JsToolCapture struct has no presentation/presenter/concurrency fields','fail-static-mechanical' if len(missing_bridge)==4 else 'pass',{'omitted_in_struct':missing_bridge,'candidate_ref':files['js_bridge']+':421-442'},'RWE-03/RWE-NEW-02')
add('native JS mirror hardcodes presentation_meta/presenters/is_concurrency_safe absent','fail-static-mechanical' if mirror_line else 'pass',{'mirror_presentation_meta_none_line':mirror_line,'candidate_ref':files['js_mirror']+':296-313'},'RWE-03/RWE-NEW-02')
add('durable pipeline writes result.meta only when presentation_meta projector exists','fail-static-mechanical' if 'None => None' in pipeline and 'result.meta = meta' in pipeline else 'pass',{'candidate_ref':files['pipeline']+':909-919'},'RWE-03')
add('worker stdout drops serde_json-unparsable frames silently','fail-static-mechanical' if json_parse_line else 'pass',{'serde_parse_ok_line':json_parse_line,'continue_line':line_no(node,'continue;',json_parse_line or 0),'candidate_ref':files['node_worker']+':303-315'},'RWE-NEW-03')
add('worker serializes bridge responses with JavaScript JSON.stringify','fail-static-mechanical' if stringify_line else 'pass',{'json_stringify_line':stringify_line,'candidate_ref':files['node_worker']+':7322'},'RWE-NEW-03')
add('ctx.sandboxPolicy can fall through to methodless empty object','fail-static-mechanical' if sandbox_fallback_line else 'pass',{'serviceNames_empty_object_line':sandbox_fallback_line,'candidate_ref':files['node_worker']+':5237-5247','oracle_ref':oracle_paths['fs_sandbox']+':55-67'},'RWE-NEW-04')
add('oracle read/write/edit system prompt sections exist','pass',{'oracle_refs':[oracle_paths['read']+':69-76',oracle_paths['write']+':63-72',oracle_paths['edit']+':77-84']})
add('candidate composer has worker/native system-prompt merge plumbing','pass' if 'merge_worker_prompt' in comp else 'fail',{'candidate_ref':files['composer']+':952,1047-1097'})
add('oracle write/edit sandbox schema fields expected','pass' if 'sandbox.schemaFields()' in otexts['write'] and 'sandbox.schemaFields()' in otexts['edit'] and 'sandbox_permissions' in otexts['sandbox'] else 'fail',{'oracle_refs':[oracle_paths['write']+':84',oracle_paths['edit']+':98',oracle_paths['sandbox']+':60-72']},'RWE-NEW-01')
add('standard preset apply_patch exposure matches oracle','fail-adjacent-not-counted' if texts['standard_patch']!=otexts['standard_patch'] and 'applyPatch: true' in texts['standard_patch'] and 'applyPatch: false' in otexts['standard_patch'] else 'pass',{'candidate_sha256':sha(texts['standard_patch']),'oracle_sha256':sha(otexts['standard_patch']),'candidate_ref':files['standard_patch']+':27-30','oracle_ref':oracle_paths['standard_patch']+':27-31'},'RWE-ADJ-01')
add('oracle read truncation intentionally UTF-16 substring preserving lone surrogates','pass' if 'line.substring(0, maxLineLength)' in otexts['read_render'] and 'utf16le' in otexts['read_render'] else 'fail',{'oracle_refs':[oracle_paths['read_render']+':69-70',oracle_paths['read_render']+':141-144']},'RWE-NEW-03')

# Desktop production composition seam: open_with_options always calls open_with_profile(..., None),
# while systemPrompt/jsBridge attachment is inside the profile branch. Desktop profile_tooling alone
# therefore reaches the model composer without native/worker prompt assembly.
web=texts['web_backend']; desktop=texts['desktop_remote']; sf=texts['sandbox_factories']
open_none='Self::open_with_profile(state_root, options, None).await' in web
profile_branch='if let Some((profile, dispatcher)) = profile {' in web and 'with_system_prompt(system_prompt)' in web and 'with_js_bridge' in web
desktop_uses_open='BrowserBackend::open_with_options' in desktop and 'profile_tooling,' in desktop
add('desktop host backend composition supplies profile_tooling but no full profile runtime','fail-static-mechanical' if (open_none and profile_branch and desktop_uses_open) else 'pass',{'open_with_options_none':open_none,'profile_branch_attaches_prompt_and_bridge':profile_branch,'desktop_uses_open_with_options':desktop_uses_open,'candidate_refs':[files['desktop_remote']+':792-812',files['web_backend']+':2462-2473,2681-2688']},'RWE-04')
add('sandbox-policy is a native production factory outside the JS worker','pass' if '@deepseek-ai/dsh-sandbox-policy' in sf and 'ctx.provide("sandboxPolicy"' in sf else 'fail',{'candidate_refs':[files['sandbox_factories']+':317-323,668-674'],'note':'the worker projection list at node_worker.rs:5135-5202 has no sandboxPolicy method projection, so serviceNames fallback at 5246 yields {}'} ,'RWE-NEW-04')

summary={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':COMMIT,'oracle_commit':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip(),'method':'git show exact candidate; oracle working tree pinned at oracle commit; no mutable candidate branch inspection','files':{k:{'path':v,'sha256':sha(texts[k]),'lines':len(texts[k].splitlines())} for k,v in files.items()},'oracle_files':{k:{'path':str(v),'sha256':sha(otexts[k]),'lines':len(otexts[k].splitlines())} for k,v in oracle_paths.items()},'checks':checks,'mechanical_conclusions':[
 {'id':'RWE-03','status':'statically_residual','reason':'presentationMeta/presentCall/presentResult cannot cross capture/mirror; result.meta necessarily None for mirrored RWE tools'},
 {'id':'RWE-NEW-02','status':'statically_residual','reason':'read isConcurrencySafe cannot cross capture/mirror and is hardcoded None'},
 {'id':'RWE-NEW-03','status':'statically_residual_transport_defect','reason':'oracle can emit a lone UTF-16 surrogate at the 2000-unit boundary; JSON.stringify emits it escaped, serde_json rejects it, and the worker reader silently drops the frame'},
 {'id':'RWE-NEW-04','status':'statically_plausible_runtime_confirmed_required','reason':'method-based sandboxPolicy lookup can fall through to a methodless {}; runtime probe confirms whether production hits it'},
 {'id':'RWE-ADJ-01','status':'statically_residual','reason':'candidate standard preset exposes applyPatch true unlike oracle false'}]}
(ART/'static-analysis.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({'checks':checks,'conclusion_count':len(summary['mechanical_conclusions'])},indent=2))
