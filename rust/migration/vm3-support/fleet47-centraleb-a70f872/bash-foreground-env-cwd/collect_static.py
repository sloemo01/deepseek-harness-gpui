#!/usr/bin/env python3
import json, subprocess, hashlib
from pathlib import Path
from datetime import datetime, timezone

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/bash-foreground-env-cwd')
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
CAND='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
F45='94dca89161d346718661593dcac0d0b06be36273'

def run(cmd,cwd=None):
    p=subprocess.run(cmd,cwd=cwd,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    return {'cmd':' '.join(map(str,cmd)),'cwd':str(cwd) if cwd else None,'returncode':p.returncode,'stdout':p.stdout,'stderr':p.stderr}

def git_show(commit,path):
    return subprocess.run(['git','show',f'{commit}:{path}'],cwd=RUST,text=True,stdout=subprocess.PIPE,check=True).stdout

def numbered(text,a,b):
    lines=text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))

def write(path,text):
    path.parent.mkdir(parents=True,exist_ok=True); path.write_text(text)

now=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
(ART/'timestamps.txt').write_text(f'static_collection_started_at={now}\n')
commands=[]
# commit/oracle metadata
meta={}
for label,repo,rev in [('candidate',RUST,CAND),('fleet45',RUST,F45),('oracle',ORACLE,'HEAD')]:
    r=run(['git','log','-1','--format=%H %ci %s',rev],repo); commands.append(r); meta[label]=r['stdout'].strip()
(ART/'commit-metadata.txt').write_text('\n'.join(f'{k}={v}' for k,v in meta.items())+'\n')
# binary verification
manifest=json.loads(Path('/Users/devin/dsh-fleet47-runtime/build-manifest.json').read_text())
binfacts={'manifest':manifest,'files':{},'verified_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z')}
for name in ('dsh','dsh-gpui'):
    p=Path('/Users/devin/dsh-fleet47-runtime')/name
    h=hashlib.sha256(p.read_bytes()).hexdigest(); st=p.stat()
    binfacts['files'][name]={'path':str(p),'sha256':h,'size':st.st_size,'mtime_epoch':st.st_mtime,'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),'manifest_sha256':manifest['binaries'][name]['sha256'],'manifest_mtime':manifest['binaries'][name]['mtime'],'sha256_matches':h==manifest['binaries'][name]['sha256'],'size_matches':st.st_size==manifest['binaries'][name]['size']}
binfacts['exact_candidate_manifest']=manifest.get('candidate_commit')==CAND and manifest.get('validation_head')==CAND
(ART/'binary-verification.json').write_text(json.dumps(binfacts,indent=2)+'\n')
(ART/'build-manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
# blob continuity for relevant files
files=[
'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs',
'rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs',
'rust/crates/shell/bash-local/src/units/u110b/process.rs',
'rust/crates/subprocess/subprocess/src/execution.rs',
'rust/crates/shell/shell-env/src/units/u114a/mod.rs',
'rust/apps/dsh/src/runtime_boot.rs',
'rust/crates/boot/app-boot/src/units/u093b/profile_context.rs',
'rust/apps/web/src/backend.rs',
]
rows=[]
for f in files:
    row={'path':f}
    for label,commit in [('fleet45',F45),('candidate',CAND)]:
        p=subprocess.run(['git','rev-parse',f'{commit}:{f}'],cwd=RUST,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        row[label+'_blob']=p.stdout.strip() if p.returncode==0 else 'ABSENT'
    row['byte_identical']=row['fleet45_blob']==row['candidate_blob']
    rows.append(row)
(ART/'fleet45-to-candidate-relevant-blobs.json').write_text(json.dumps(rows,indent=2)+'\n')
diff=run(['git','diff','--unified=4',F45,CAND,'--']+files,RUST)
commands.append(diff); (ART/'fleet45-to-candidate-relevant.diff').write_text(diff['stdout']+('\nSTDERR:\n'+diff['stderr'] if diff['stderr'] else ''))
# grep evidence
for name,args in [
 ('workingdir-sandbox-grep',['git','grep','-n','workingDirectory\\|working_directory',CAND,'--','rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs']),
 ('workingdir-app-boot-grep',['git','grep','-n','workingDirectory\\|working_directory',CAND,'--','rust/crates/boot/app-boot/src/units/u093a','rust/apps/dsh/src']),
 ('backend-interop-gap-grep',['git','grep','-n','working-directory resolution is a documented',CAND,'--','rust/apps/web/src/backend.rs']),
]:
    r=run(args,RUST); commands.append(r); (ART/(name+'.txt')).write_text('cmd: '+r['cmd']+'\nreturncode: '+str(r['returncode'])+'\nstdout:\n'+r['stdout']+'\nstderr:\n'+r['stderr'])
# rust excerpts
rust_ranges={
'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs':[(90,98),(590,605),(692,703),(755,825),(892,940),(994,1040),(1123,1145),(1322,1335),(1337,1368),(1932,1946),(1999,2034)],
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs':[(546,549)],
'rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs':[(663,681),(1295,1299)],
'rust/crates/subprocess/subprocess/src/execution.rs':[(60,65)],
'rust/crates/shell/bash-local/src/units/u110b/process.rs':[(57,113),(130,133),(198,236),(541,544)],
'rust/crates/shell/shell-env/src/units/u114a/mod.rs':[(16,37),(98,105),(334,377)],
'rust/crates/boot/app-boot/src/units/u093b/profile_context.rs':[(21,39)],
'rust/apps/dsh/src/runtime_boot.rs':[(447,450)],
'rust/apps/web/src/backend.rs':[(2575,2585),(6843,6849)],
}
for f,ranges in rust_ranges.items():
    text=git_show(CAND,f); out=f'exact candidate {CAND}  {f}\n\n'
    for a,b in ranges: out+=f'--- lines {a}-{b} ---\n'+numbered(text,a,b)+'\n'
    write(ART/'source-rust-a70f872'/(f.replace('/','__')+'.txt'),out)
# oracle excerpts
oracle_ranges={
'packages/shell/tool-bash/src/index.ts':[(30,38),(176,183),(365,381),(426,435),(464,479),(534,540)],
'packages/session/working-directory/src/index.ts':[(155,189)],
'packages/shell/shell-env/src/index.ts':[(164,200)],
'packages/shell/bash-local/src/index.ts':[(37,65),(100,106),(157,166),(360,382)],
'packages/subprocess/subprocess/src/types.ts':[(21,52),(123,132)],
'packages/shell/tool-bash/src/render.ts':[(1,20),(45,65)],
'packages/shell/tool-bash/tests/tools.spec.ts':[(388,398)],
}
for f,ranges in oracle_ranges.items():
    path=ORACLE/f; lines=path.read_text().splitlines(); out=f'oracle checkout {meta["oracle"]}  {f}\n\n'
    for a,b in ranges:
        out+=f'--- lines {a}-{b} ---\n'+''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))+'\n'
    write(ART/'source-oracle'/(f.replace('/','__')+'.txt'),out)
(ART/'commands.log').write_text('\n'.join(c['cmd'] for c in commands)+'\n')
(ART/'timestamps.txt').write_text((ART/'timestamps.txt').read_text()+f'static_collection_finished_at={datetime.now(timezone.utc).isoformat().replace("+00:00","Z")}\n')
print(json.dumps({'ok':True,'artifact':str(ART),'oracle':meta['oracle'],'binary_exact':binfacts['exact_candidate_manifest']},indent=2))
