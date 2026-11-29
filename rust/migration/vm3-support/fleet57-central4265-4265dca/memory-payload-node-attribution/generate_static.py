#!/usr/bin/env python3
import subprocess, json, hashlib, re, os
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/memory-payload-node-attribution')
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
CAND='4265dcaee0524760e053106a80a1dab890e3831f'
REV={'fleet45':'94dca89161d346718661593dcac0d0b06be36273','fleet53':'6839679c8d6163bd9a392e397c242a1b385b661f','fleet54':'4e9cc5011a648ce53bcf7f3de5bf58f6454b7057','fleet55':'973e20525b92dc7cd03d9f693c4dac30531dc9eb','fleet56':'71192adb8480ad4c6102f808a241edc620829e61','candidate':CAND}
FILES=['rust/apps/cli/src/legacy-payload-materializer.mjs','rust/apps/cli/src/profile_resolution.rs','rust/crates/boot/app-boot/src/units/u093a/inventory.rs','rust/apps/dsh/src/runtime_boot.rs','rust/crates/cordis/src/js_bridge/node_worker.rs']
def gitshow(rev,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{rev}:{path}'])
def sha(b): return hashlib.sha256(b).hexdigest()
def md5(b): return hashlib.md5(b).hexdigest()
# identity
identity={'candidate_commit':CAND,'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'method':'git show exact revisions from /Users/devin/repos/deepseek-harness-gpui','files':{}}
for f in FILES:
    d={}
    for label,rev in REV.items():
        try: b=gitshow(rev,f)
        except subprocess.CalledProcessError: continue
        d[label]={'sha256':sha(b),'md5':md5(b),'bytes':len(b)}
    for label in ('fleet45','fleet53','fleet54','fleet55','fleet56'):
        if label in d and 'candidate' in d: d[f'identical_candidate_{label}']=d[label]['sha256']==d['candidate']['sha256']
    identity['files'][f]=d
(ART/'static-source-identity.json').write_text(json.dumps(identity,indent=2))
# exact excerpts with line numbers
ranges={
 'rust/apps/dsh/src/runtime_boot.rs':[(150,205)],
 'rust/apps/cli/src/profile_resolution.rs':[(1,45),(265,340),(685,715)],
 'rust/apps/cli/src/legacy-payload-materializer.mjs':[(1,20),(125,155),(250,295),(325,360),(375,400),(410,505)],
 'rust/crates/cordis/src/js_bridge/node_worker.rs':[(35,60),(180,220),(265,310),(5337,5395)],
 'rust/crates/boot/app-boot/src/units/u093a/inventory.rs':[(1,35)]
}
out=[]
for f,rs in ranges.items():
    txt=gitshow(CAND,f).decode('utf-8','replace').splitlines()
    out.append(f'--- {CAND}:{f}')
    for a,b in rs:
        out.append(f'--- lines {a}-{b}')
        for i in range(a,min(b,len(txt))+1): out.append(f'{i:5d}\t{txt[i-1]}')
(ART/'static-source-excerpts.txt').write_text('\n'.join(out)+'\n')
# admissions extraction
def admissions(rev):
    txt=gitshow(rev,'rust/crates/boot/app-boot/src/units/u093a/inventory.rs').decode()
    m=re.search(r'pub const EXPLICIT_LEGACY_ADMISSIONS: &\[LegacyAdmission\] = &\[(.*?)\n\];',txt,re.S)
    return re.findall(r'name: "([^"]+)"',m.group(1)) if m else []
sets={k:admissions(v) for k,v in REV.items()}
ad={'candidate_commit':CAND,'source_path':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','method':'git show exact revisions; regex name entries inside pub const EXPLICIT_LEGACY_ADMISSIONS block','counts':{k:len(v) for k,v in sets.items()},'candidate_equals_fleet56':sets['candidate']==sets['fleet56'],'candidate_equals_fleet55':sets['candidate']==sets['fleet55'],'candidate_equals_fleet54':sets['candidate']==sets['fleet54'],'candidate_equals_fleet53':sets['candidate']==sets['fleet53'],'added_vs_fleet45':sorted(set(sets['candidate'])-set(sets['fleet45'])),'removed_vs_fleet45':sorted(set(sets['fleet45'])-set(sets['candidate'])),'added_vs_fleet56':sorted(set(sets['candidate'])-set(sets['fleet56'])),'removed_vs_fleet56':sorted(set(sets['fleet56'])-set(sets['candidate'])),'added_vs_fleet55':sorted(set(sets['candidate'])-set(sets['fleet55'])),'removed_vs_fleet55':sorted(set(sets['fleet55'])-set(sets['candidate'])),'candidate_client_ui_admissions':sorted(x for x in sets['candidate'] if 'client-ui' in x)}
(ART/'admission-diff.json').write_text(json.dumps(ad,indent=2))
# grep verification at exact commit; grep exit 1 is meaningful no-match
def run(cmd):
    p=subprocess.run(cmd,cwd=REPO,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    return p.returncode,p.stdout,p.stderr
heapcmd=['git','grep','-n','-E','max-old-space-size|max_semi_space|max-semi-space|heap-size|heap_size',CAND,'--','rust/apps/dsh','rust/apps/cli','rust/crates/cordis/src/js_bridge','rust/apps/dsh-gpui']
desktopcmd=['git','grep','-n','-E','desktop_surface|register_desktop|DESKTOP_REPLACED|replaced_client|replaced_api',CAND,'--','rust/apps/dsh','rust/crates/boot/app-boot']
lines=[f"captured_at={datetime.now(timezone.utc).isoformat().replace('+00:00','Z')}", 'heap grep command: git grep -n -E max-old-space-size\\|max_semi_space\\|max-semi-space\\|heap-size\\|heap_size '+CAND+' -- rust/apps/dsh rust/apps/cli rust/crates/cordis/src/js_bridge rust/apps/dsh-gpui']
rc,so,se=run(heapcmd); lines += [f'heap_grep_rc={rc}',so.strip()]
lines += ['desktop replacement plane grep: git grep -n -E desktop_surface\\|register_desktop\\|DESKTOP_REPLACED\\|replaced_client\\|replaced_api '+CAND+' -- rust/apps/dsh rust/crates/boot/app-boot']
rc2,so2,se2=run(desktopcmd); lines += [f'desktop_grep_rc={rc2}',so2.strip()]
(ART/'static-grep-verification.txt').write_text('\n'.join(x for x in lines if x!='')+'\n')
# oracle excerpts
oracle_ex=[]
orev=subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip()
for path,a,b in [('apps/desktop/README.md',120,132),('apps/cli/README.md',40,52),('packages/boot/plugin-manager/src/official-install-target.ts',42,56)]:
    linesf=Path(ORACLE,path).read_text().splitlines()
    oracle_ex.append(f'--- /Users/devin/repos/deepseek-harness/{path}:{a}-{b} (oracle HEAD {orev})')
    for i in range(a,b+1): oracle_ex.append(f'{i:5d}\t{linesf[i-1]}')
(ART/'oracle-excerpts.txt').write_text('\n'.join(oracle_ex)+'\n')
# host node env
host={}
for key,cmd in [('node',['/opt/homebrew/bin/node','--version']),('npm',['/opt/homebrew/bin/npm','--version'])]:
    try: host[key]=subprocess.check_output(cmd,text=True).strip()
    except Exception as e: host[key]='ERROR '+str(e)
host['captured_at']=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
(ART/'host-node-environment.json').write_text(json.dumps(host,indent=2))
print(json.dumps({'identity':'static-source-identity.json','candidate_counts':ad['counts'],'heap_grep_rc':rc,'desktop_grep_rc':rc2,'oracle_head':orev},indent=2))
