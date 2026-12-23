#!/usr/bin/env python3
import json, shutil, subprocess
from pathlib import Path
SRC=Path('/Users/devin/g11p-stores')
OUT=Path('/Users/devin/loader-stores')
STORE=Path('/Users/devin/g11p-pnpm-store')
ADD={
 'github:borui1757-cmd/dsh-gate',
 'github:todaywei/dsh-wei-sitecontrol',
 'github:littlefishstars/dsh-init-command',
}
REMOVE5={'@potterhe/dsh-helloworld'}
REMOVE20={'@potterhe/dsh-helloworld','dsh-better-sidebar','dsh-clawshell'}

def clone(src,dst):
    if dst.exists():shutil.rmtree(dst)
    dst.parent.mkdir(parents=True,exist_ok=True)
    result=subprocess.run(['cp','-Rc',str(src),str(dst)],capture_output=True,text=True)
    if result.returncode:shutil.copytree(src,dst,symlinks=True)

def pkgpath(store):return store/'home/profiles/desktop/package.json'
def load(store):return json.loads(pkgpath(store).read_text())
def save(store,pkg):pkgpath(store).write_text(json.dumps(pkg,indent=2)+'\n')
def remove_bundles(store,names):
    pkg=load(store); bundles=pkg.setdefault('dsh',{}).setdefault('profile',{}).setdefault('bundles',[])
    pkg['dsh']['profile']['bundles']=[x for x in bundles if x not in names];save(store,pkg)
def run(store,args):
    log=(store/'loader-install.log').open('a')
    print('+',' '.join(args),file=log,flush=True)
    result=subprocess.run(args,cwd=store/'home/profiles/desktop',stdout=log,stderr=subprocess.STDOUT,text=True,timeout=600)
    log.close()
    if result.returncode:raise RuntimeError(f'failed {args}; see {store}/loader-install.log')
def install(store,spec):
    pkg=load(store);before=set(pkg.get('dependencies',{}))
    run(store,['pnpm','add','--ignore-scripts','--store-dir',str(STORE),'--config.fetch-retries=1',spec])
    pkg=load(store);added=[x for x in pkg.get('dependencies',{}) if x not in before]
    if len(added)!=1:raise RuntimeError(f'{spec}: expected one dependency, got {added}')
    name=added[0]
    bundles=pkg.setdefault('dsh',{}).setdefault('profile',{}).setdefault('bundles',[])
    if name not in bundles:bundles.append(name)
    save(store,pkg)
    meta=json.loads((store/'home/profiles/desktop/node_modules'/name/'package.json').read_text())
    return name,meta.get('version'),spec

def finish(store,names_versions):
    cohort={name:{'version':version,'spec':spec} for name,version,spec in names_versions}
    (store/'plugin-cohort.json').write_text(json.dumps(cohort,indent=2)+'\n')

if OUT.exists():shutil.rmtree(OUT)
OUT.mkdir()
clone(SRC/'count-0',OUT/'count-0')
(OUT/'count-0/plugin-cohort.json').write_text('{}\n')
# count 5: four carried forward plus dsh-gate.
clone(SRC/'count-5',OUT/'count-5')
for name in REMOVE5:
    run(OUT/'count-5',['pnpm','remove','--ignore-scripts','--store-dir',str(STORE),name])
remove_bundles(OUT/'count-5',REMOVE5)
base5=[]
cohort=json.loads((OUT/'count-5/plugin-cohort.json').read_text())
for name,meta in cohort.items():
    if name not in REMOVE5:base5.append((name,meta['version'],meta['spec']))
added5=[install(OUT/'count-5','github:borui1757-cmd/dsh-gate')]
finish(OUT/'count-5',base5+added5)
# count 20: count-20 minus helloworld/better-sidebar/clawshell plus gate/wei/init.
clone(SRC/'count-20',OUT/'count-20')
for name in REMOVE20:
    run(OUT/'count-20',['pnpm','remove','--ignore-scripts','--store-dir',str(STORE),name])
remove_bundles(OUT/'count-20',REMOVE20)
cohort=json.loads((OUT/'count-20/plugin-cohort.json').read_text())
base20=[]
for name,meta in cohort.items():
    if name not in REMOVE20:base20.append((name,meta['version'],meta['spec']))
added=[]
for spec in ADD:added.append(install(OUT/'count-20',spec))
finish(OUT/'count-20',base20+added)
print(json.dumps({'count5':base5+added5,'count20':base20+added},indent=2))
