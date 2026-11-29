#!/usr/bin/env python3
import subprocess, json, hashlib, os, re, datetime
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/file-rwe-tools-residual'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
CAND='31fa71b4669701467269b310d760e99e69779a77'
OLD='94dca89161d346718661593dcac0d0b06be36273'

def gitshow(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'], text=True)

def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(s): return s.splitlines()
def find_line(src, needle, start=0):
    for i,l in enumerate(src.splitlines(),1):
        if i>=start and needle in l: return i
    return None

def excerpt(path, content, ranges):
    ls=content.splitlines()
    out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b}')
        for n in range(a,min(b,len(ls))+1): out.append(f'{n:6d}\t{ls[n-1]}')
    return '\n'.join(out)+'\n'

paths={
 'backend':'rust/apps/web/src/backend.rs',
 'u107a_mod':'rust/crates/fs/tool-fs/src/units/u107a/mod.rs',
 'window':'rust/crates/fs/tool-fs/src/units/u107a/window.rs',
 'executor':'rust/crates/fs/tool-fs/src/units/u107a/executor.rs',
 'text':'rust/crates/fs/tool-fs/src/units/u107a/text.rs',
 'local':'rust/crates/fs/fs-local/src/local.rs',
 'cards':'rust/crates/client/ui-tool/src/units/u127a/cards.rs',
 'composer':'rust/crates/api/session-controller/src/units/u002/composer.rs',
 'desktop_remote':'rust/apps/dsh/src/desktop_remote.rs',
}
cand={k:gitshow(CAND,p) for k,p in paths.items()}
old={k:gitshow(OLD,p) for k,p in paths.items() if k!='executor'}
# executor existed but was not in prior artifact set; compare too where possible.
try: old['executor']=gitshow(OLD,paths['executor'])
except Exception: pass
backend=cand['backend']
checks=[]
def add(check,result,evidence,defect=None):
    checks.append({'check':check,'result':result,'evidence':evidence, **({'defect':defect} if defect else {})})

add('exact candidate source readable','PASS',f'git show {CAND}:<path> succeeded for {len(paths)} production-relevant files')
# Identity/change discipline
same={k: sha(cand[k])==sha(old.get(k,'')) for k in cand if k in old}
add('production fs implementation unchanged since fleet45','NO CHANGE' if all(same[k] for k in ['u107a_mod','window','text','local','cards','composer','desktop_remote']) else 'CHANGED',json.dumps(same,sort_keys=True))
# Relevant backend region 1706-2075 byte identity (line numbers unchanged because diff is later)
def region(src,a,b): return '\n'.join(src.splitlines()[a-1:b])+'\n'
add('backend native file-tool block unchanged since fleet45','NO CHANGE' if region(backend,1706,2075)==region(old['backend'],1706,2075) else 'CHANGED',f"old_sha256={sha(region(old['backend'],1706,2075))} candidate_sha256={sha(region(backend,1706,2075))}")

# Mechanical candidate facts
facts={}
for name,needle in [
 ('obs_key','agent.id().as_str()'),('new_local','LocalFileSystem::new(&context.cwd'),('read_bytes_cap','read_bytes(&target, caps.max_file_bytes)'),
 ('schema_write','Operation::Write =>'),('presentation_meta','presentation_meta: Some'),('register_native','register_native_file_tools'),
 ('from_utf16_lossy','String::from_utf16_lossy(&kept)')]:
    facts[name]=find_line(backend if name not in ('read_bytes_cap','from_utf16_lossy') else (cand['u107a_mod'] if name=='read_bytes_cap' else cand['window']),needle)
facts['local_too_large']=find_line(cand['local'],'bytes exceeds the {max}-byte limit')
facts['local_mutex_field']=find_line(cand['local'],'mutations: Mutex<()>')
facts['local_lock_write']=find_line(cand['local'],'let _guard = self.lock_mutations()?')
facts['write_output_path']=find_line(cand['u107a_mod'],'"before":outcome.before, "after":outcome.after')
facts['cards_require_diffs']=find_line(cand['cards'],'let diffs = record.get("diffs")?;')
facts['cards_read_lang']=find_line(cand['cards'],'pub lang: Option<String>')
facts['composer_empty_prompt']=find_line(cand['composer'],'system_prompt: Arc::new(SystemPrompt::new())')
facts['desktop_open_backend']=find_line(cand['desktop_remote'],'BrowserBackend::open(state_root)')

schema_region='\n'.join(backend.splitlines()[1792:1889])
facts['write_schema_has_sandbox_permissions']='sandbox_permissions' in schema_region
facts['write_schema_has_justification']='justification' in schema_region
facts['edit_schema_has_sandbox_permissions']='sandbox_permissions' in schema_region and schema_region.find('sandbox_permissions')>schema_region.find('Operation::Edit')
facts['edit_schema_has_justification']='justification' in schema_region and schema_region.find('justification')>schema_region.find('Operation::Edit')
meta_region='\n'.join(backend.splitlines()[1897:1916])
facts['presentation_meta_has_lang']='lang' in meta_region
facts['presentation_meta_has_diffs']='diffs' in meta_region
window_struct='\n'.join(cand['window'].splitlines()[11:21])
facts['window_read_result_has_truncatedByBytes']='truncated' in window_struct
facts['guidance_read_present']= 'Use the read tool' in backend or 'Use the read tool' in cand['composer']
facts['guidance_write_present']= 'Read an existing file before overwriting' in backend or 'Read an existing file before overwriting' in cand['composer']
facts['guidance_edit_present']= 'Read a file before editing' in backend or 'Read a file before editing' in cand['composer']
# repository-wide production guidance grep equivalents are recorded separately by command; this checks backend/composer only.

# oracle facts with line numbers from current oracle tree
oracle_files=['packages/fs/tool-fs/src/read.ts','packages/fs/tool-fs/src/read-render.ts','packages/fs/tool-fs/src/write.ts','packages/fs/tool-fs/src/edit.ts','packages/fs/fs-local/src/index.ts','packages/fs/fs-observation-policy/src/index.ts','packages/fs/fs-sandbox/src/index.ts','packages/bundle/base/cordis.patch.yml','packages/util/code-language/src/index.ts','packages/client/ui-tool/src/client/tool/models/diff-card-model.ts','packages/client/ui-tool/src/client/tool/models/read-card-model.ts']
oracle={p:open(os.path.join(ORACLE,p)).read() for p in oracle_files}
ofacts={
 'oracle_head':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'read_stream_threshold':find_line(oracle['packages/fs/tool-fs/src/read.ts'],'STREAM_MIN_SIZE'),
 'read_streaming':find_line(oracle['packages/fs/tool-fs/src/read.ts'],'streamText(target'),
 'read_render_inference':find_line(oracle['packages/fs/tool-fs/src/read.ts'],'truncatedByBytes = value.lines.length'),
 'read_meta_lang':find_line(oracle['packages/fs/tool-fs/src/read.ts'],'const lang = langFromPath'),
 'write_schema_escalation':find_line(oracle['packages/fs/tool-fs/src/write.ts'],'sandbox.schemaFields()'),
 'write_policy':find_line(oracle['packages/fs/tool-fs/src/write.ts'],'resolvePolicy'),
 'write_meta_diffs':find_line(oracle['packages/fs/tool-fs/src/write.ts'],'diffs: value.before === null'),
 'edit_schema_escalation':find_line(oracle['packages/fs/tool-fs/src/edit.ts'],'sandbox.schemaFields()'),
 'edit_policy':find_line(oracle['packages/fs/tool-fs/src/edit.ts'],'resolvePolicy'),
 'edit_meta_diffs':find_line(oracle['packages/fs/tool-fs/src/edit.ts'],'diffs: computeHunkDiffs'),
 'local_lock_map':find_line(oracle['packages/fs/fs-local/src/index.ts'],'private locks = new Map'),
 'observation_owner_session':find_line(oracle['packages/fs/fs-observation-policy/src/index.ts'],'agent?.session'),
 'sandboxed_fs':find_line(oracle['packages/fs/fs-sandbox/src/index.ts'],'class SandboxedFileSystem'),
 'base_fs_sandbox_mount':find_line(oracle['packages/bundle/base/cordis.patch.yml'],"name: '@deepseek-ai/dsh-fs-sandbox'"),
 'read_lang_hint':find_line(oracle['packages/util/code-language/src/index.ts'],'readLangHintForPath'),
}

# Defect determinations mechanically grounded in candidate facts.
determinations={
 'RWE-01': {'status':'residual','why':f"candidate u107a/mod.rs:{facts['read_bytes_cap']} caps the whole read at max_file_bytes and local.rs:{facts['local_too_large']} returns TooLarge; oracle read.ts:{ofacts['read_streaming']} streams at/above streamMinSize"},
 'RWE-02': {'status':'residual','why':f"production window ReadResult has no truncatedByBytes field ({'present' if facts['window_read_result_has_truncatedByBytes'] else 'absent'}), while backend.rs:{find_line(backend,'truncated_by_bytes: value')} defaults absent metadata to false; oracle read.ts:{ofacts['read_render_inference']} infers byte truncation mechanically before rendering"},
 'RWE-03': {'status':'residual','why':f"backend presentation_meta block lines 1898-1915 has lang={facts['presentation_meta_has_lang']} diffs={facts['presentation_meta_has_diffs']}; oracle write.ts:{ofacts['write_meta_diffs']} and edit.ts:{ofacts['edit_meta_diffs']} compute diffs, read.ts:{ofacts['read_meta_lang']} persists lang"},
 'RWE-04': {'status':'residual','why':f"composer.rs:{facts['composer_empty_prompt']} constructs an empty SystemPrompt and backend/composer guidance booleans are {facts['guidance_read_present']}/{facts['guidance_write_present']}/{facts['guidance_edit_present']}"},
 'RWE-05': {'status':'residual','why':f"backend.rs:{facts['new_local']} constructs a fresh LocalFileSystem per tool execution; local.rs:{facts['local_mutex_field']} keeps the mutex inside each provider, unlike oracle fs-local/index.ts:{ofacts['local_lock_map']} shared per-target lock map"},
 'RWE-06': {'status':'residual','why':f"backend.rs:{facts['obs_key']} keys observations by agent id, unlike oracle fs-observation-policy/index.ts:{ofacts['observation_owner_session']} keying by actor.agent.session"},
 'RWE-07': {'status':'residual','why':f"window.rs:{facts['from_utf16_lossy']} uses String::from_utf16_lossy after taking UTF-16 units, replacing a split surrogate with U+FFFD"},
 'RWE-08': {'status':'residual','why':f"desktop_remote.rs:{facts['desktop_open_backend']} opens BrowserBackend directly; backend write/edit schemas lack sandbox_permissions/justification and backend.rs:{facts['new_local']} uses plain LocalFileSystem; oracle base mounts fs-sandbox at cordis.patch.yml:{ofacts['base_fs_sandbox_mount']} and write/edit resolve policy at write.ts:{ofacts['write_policy']}/edit.ts:{ofacts['edit_policy']}"},
}
for defect,d in determinations.items(): add(defect+' mechanical parity', 'FAIL' if d['status']=='residual' else 'PASS', d['why'], defect)

# Write excerpts
os.makedirs(ART,exist_ok=True)
with open(os.path.join(ART,'candidate-source-excerpts.txt'),'w') as f:
    f.write(excerpt(paths['backend'],backend,[(1706,1778),(1780,1945),(2053,2075)]))
    f.write('\n')
    f.write(excerpt(paths['u107a_mod'],cand['u107a_mod'],[(120,235)]))
    f.write('\n')
    f.write(excerpt(paths['window'],cand['window'],[(1,125)]))
    f.write('\n')
    f.write(excerpt(paths['local'],cand['local'],[(13,29),(87,94),(156,224),(358,390)]))
    f.write('\n')
    f.write(excerpt(paths['cards'],cand['cards'],[(148,249)]))
    f.write('\n')
    f.write(excerpt(paths['composer'],cand['composer'],[(2075,2086)]))
    f.write('\n')
    f.write(excerpt(paths['desktop_remote'],cand['desktop_remote'],[(667,706)]))
with open(os.path.join(ART,'oracle-source-excerpts.txt'),'w') as f:
    for p,ranges in {
      'packages/fs/tool-fs/src/read.ts':[(63,85),(108,148)],
      'packages/fs/tool-fs/src/read-render.ts':[(172,190)],
      'packages/fs/tool-fs/src/write.ts':[(45,85),(104,132)],
      'packages/fs/tool-fs/src/edit.ts':[(26,38),(76,99),(114,148)],
      'packages/fs/fs-local/src/index.ts':[(108,146)],
      'packages/fs/fs-observation-policy/src/index.ts':[(21,41),(61,70)],
      'packages/fs/fs-sandbox/src/index.ts':[(47,88)],
      'packages/bundle/base/cordis.patch.yml':[(551,554)],
      'packages/util/code-language/src/index.ts':[(217,233)],
    }.items(): f.write(excerpt(p,oracle[p],ranges)+'\n')
# hashes
hash_rows=[]
for k in sorted(cand):
    row={'key':k,'path':paths[k],'candidate_sha256':sha(cand[k]),'fleet45_sha256':sha(old[k]) if k in old else None,'same_as_fleet45':k in old and sha(cand[k])==sha(old[k])}
    hash_rows.append(row)
with open(os.path.join(ART,'source-identity-fleet45-vs-candidate.json'),'w') as f: json.dump(hash_rows,f,indent=2)
result={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':CAND,'fleet45_candidate_commit':OLD,'oracle_head':ofacts['oracle_head'],'facts':facts,'oracle_facts':ofacts,'checks':checks,'determinations':determinations,'source_hashes':hash_rows}
with open(os.path.join(ART,'static-analysis.json'),'w') as f: json.dump(result,f,indent=2)
print(json.dumps({'checks':len(checks),'defects':determinations,'artifact':ART},indent=2))
