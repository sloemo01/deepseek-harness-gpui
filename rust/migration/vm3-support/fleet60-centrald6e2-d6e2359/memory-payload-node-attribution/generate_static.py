#!/usr/bin/env python3
"""fleet60 exact-source static validation for memory/payload/node attribution."""
import subprocess, json, hashlib, re
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/memory-payload-node-attribution')
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
CAND='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
REV={
 'fleet45':'94dca89161d346718661593dcac0d0b06be36273',
 'fleet53':'6839679c8d6163bd9a392e397c242a1b385b661f',
 'fleet57':'4265dcaee0524760e053106a80a1dab890e3831f',
 'fleet58':'725e33f29b3c3e336fa9aade145c7de68d95701b',
 'candidate':CAND,
}
FILES=['rust/apps/cli/src/legacy-payload-materializer.mjs','rust/apps/cli/src/profile_resolution.rs','rust/crates/boot/app-boot/src/units/u093a/inventory.rs','rust/apps/dsh/src/runtime_boot.rs','rust/crates/cordis/src/js_bridge/node_worker.rs']
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def gitshow(rev,path):
    p=subprocess.run(['git','-C',REPO,'show',f'{rev}:{path}'],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    if p.returncode:
        raise subprocess.CalledProcessError(p.returncode,p.args,output=p.stdout,stderr=p.stderr)
    return p.stdout
def sha(b): return hashlib.sha256(b).hexdigest()
def md5(b): return hashlib.md5(b).hexdigest()
identity={'candidate_commit':CAND,'generated_at':utc(),'method':'git show exact revisions from /Users/devin/repos/deepseek-harness-gpui','files':{}}
for f in FILES:
    d={}
    for label,rev in REV.items():
        try: b=gitshow(rev,f)
        except subprocess.CalledProcessError: continue
        d[label]={'sha256':sha(b),'md5':md5(b),'bytes':len(b)}
    for label in ('fleet45','fleet53','fleet57','fleet58'):
        if label in d and 'candidate' in d: d[f'identical_candidate_{label}']=d[label]['sha256']==d['candidate']['sha256']
    identity['files'][f]=d
(ART/'static-source-identity.json').write_text(json.dumps(identity,indent=2))
ranges={
 'rust/apps/dsh/src/runtime_boot.rs':[(150,205),(600,620)],
 'rust/apps/cli/src/profile_resolution.rs':[(1,45),(265,340),(685,715)],
 'rust/apps/cli/src/legacy-payload-materializer.mjs':[(1,20),(125,155),(250,295),(325,360),(375,400),(410,505)],
 'rust/crates/cordis/src/js_bridge/node_worker.rs':[(35,80),(197,235),(270,315),(918,970),(3890,3925),(7355,7380),(5450,5512)],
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
def admissions(rev):
    txt=gitshow(rev,'rust/crates/boot/app-boot/src/units/u093a/inventory.rs').decode()
    m=re.search(r'pub const EXPLICIT_LEGACY_ADMISSIONS: &\[LegacyAdmission\] = &\[(.*?)\n\];',txt,re.S)
    return re.findall(r'name: "([^"]+)"',m.group(1)) if m else []
sets={k:admissions(v) for k,v in REV.items()}
ad={'candidate_commit':CAND,'source_path':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','method':'git show exact revisions; regex name entries inside pub const EXPLICIT_LEGACY_ADMISSIONS block','counts':{k:len(v) for k,v in sets.items()},'candidate_equals_fleet58':sets['candidate']==sets['fleet58'],'candidate_equals_fleet57':sets['candidate']==sets['fleet57'],'candidate_equals_fleet53':sets['candidate']==sets['fleet53'],'added_vs_fleet45':sorted(set(sets['candidate'])-set(sets['fleet45'])),'removed_vs_fleet45':sorted(set(sets['fleet45'])-set(sets['candidate'])),'added_vs_fleet58':sorted(set(sets['candidate'])-set(sets['fleet58'])),'removed_vs_fleet58':sorted(set(sets['fleet58'])-set(sets['candidate'])),'candidate_client_ui_admissions_count':len([x for x in sets['candidate'] if 'client-ui' in x]),'candidate_has_client_remote_connection':'@deepseek-ai/dsh-client-remote-connection' in sets['candidate']}
(ART/'admission-diff.json').write_text(json.dumps(ad,indent=2))
def run(cmd):
    p=subprocess.run(cmd,cwd=REPO,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    return p.returncode,p.stdout,p.stderr
lines=[f'captured_at={utc()}']
heapcmd=['git','grep','-n','-E','max-old-space-size|max_semi_space|max-semi-space|heap-size|heap_size',CAND,'--','rust/apps/dsh','rust/apps/cli','rust/crates/cordis/src/js_bridge','rust/apps/dsh-gpui']
lines.append('heap grep command: '+' '.join(heapcmd))
rc,so,se=run(heapcmd); lines += [f'heap_grep_rc={rc}',so.strip()]
desktopcmd=['git','grep','-n','-E','desktop_surface|register_desktop|DESKTOP_REPLACED|replaced_client|replaced_api',CAND,'--','rust/apps/dsh','rust/crates/boot/app-boot']
lines.append('desktop replacement plane grep: '+' '.join(desktopcmd))
rc2,so2,se2=run(desktopcmd); lines += [f'desktop_grep_rc={rc2}',so2.strip()]
(ART/'static-grep-verification.txt').write_text('\n'.join(x for x in lines if x!='')+'\n')
oracle_ex=[]
orev=subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip()
for path,a,b in [('apps/desktop/README.md',120,132),('apps/cli/README.md',40,52),('packages/boot/plugin-manager/src/official-install-target.ts',42,56)]:
    linesf=Path(ORACLE,path).read_text().splitlines()
    oracle_ex.append(f'--- /Users/devin/repos/deepseek-harness/{path}:{a}-{b} (oracle HEAD {orev})')
    for i in range(a,min(b,len(linesf))+1): oracle_ex.append(f'{i:5d}\t{linesf[i-1]}')
(ART/'oracle-excerpts.txt').write_text('\n'.join(oracle_ex)+'\n')
diffstat=subprocess.run(['git','-C',REPO,'diff','--stat',REV['fleet58'],CAND,'--']+FILES,text=True,stdout=subprocess.PIPE).stdout
diff=subprocess.run(['git','-C',REPO,'diff','--unified=4',REV['fleet58'],CAND,'--']+FILES,text=True,stdout=subprocess.PIPE).stdout
(ART/'lane-diff-fleet58-to-candidate.txt').write_text(diffstat+'\n'+diff)
try:
    rt=gitshow(REV['fleet45'],'rust/apps/dsh/src/runtime_boot.rs').decode().splitlines()
    ex=[]
    for i in range(380, min(412,len(rt))+1): ex.append(f'{i:5d}\t{rt[i-1]}')
    (ART/'fleet45-report-envelope-excerpt.txt').write_text(f"--- {REV['fleet45']}:rust/apps/dsh/src/runtime_boot.rs:380-412\n"+'\n'.join(ex)+'\n')
except Exception as e:
    (ART/'fleet45-report-envelope-excerpt.txt').write_text('unavailable: '+repr(e)+'\n')
def cmdout(cmd):
    p=subprocess.run(cmd,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    return {'command':cmd,'rc':p.returncode,'stdout':p.stdout.strip(),'stderr':p.stderr.strip()}
host={'captured_at':utc(),'which_node':cmdout(['/usr/bin/which','node']),'node_version':cmdout(['node','--version']),'which_npm':cmdout(['/usr/bin/which','npm']),'npm_version':cmdout(['npm','--version'])}
(ART/'host-node-environment.json').write_text(json.dumps(host,indent=2))
try:
    head=subprocess.check_output(['git','-C','/Users/devin/dsh-central-baea','rev-parse','HEAD'],text=True).strip()
except Exception as e: head='unavailable '+repr(e)
(ART/'source-checkout-verification.txt').write_text(f'captured_at={utc()}\n/Users/devin/dsh-central-baea HEAD={head}\nexpected={CAND}\nexact={head==CAND}\n')
print(json.dumps({'wrote':str(ART),'candidate':CAND,'oracle_head':orev,'admission_counts':ad['counts'],'candidate_equals_fleet58':ad['candidate_equals_fleet58']},indent=2))
