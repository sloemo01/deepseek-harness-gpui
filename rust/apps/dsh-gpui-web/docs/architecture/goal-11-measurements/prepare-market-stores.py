#!/usr/bin/env python3
import json, shutil, subprocess, sys
from pathlib import Path

SRC=Path('/Users/devin/g11-fixtures/store-original')
ROOT=Path('/Users/devin/g11p-stores')
STORE=Path('/Users/devin/g11p-pnpm-store')
FIRST5=[
 'github:acae2w3/dsh-kards-pilot',
 'github:little-thing/claude-code-mode',
 'github:pugyy/dxkjailbreak',
 'github:potterhe/dsh-helloworld',
 'github:srelka/dsh-ultracode',
]
NEXT15=[
 'github:omdsh-dev/dsh-better-sidebar',
 'github:nwflower/dsh-claude-style',
 'github:michengai/dsh-codex-ui',
 'github:omdsh-dev/dsh-genui',
 'github:kingofsoysauce/dsh-liang-skin',
 'github:dshplugin/dsh-plugin-hub',
 'github:elysia395/dsh-wallpaper-engine',
 'github:vlln/whale-girl',
 'github:meteornox/deepseek-balance-whale-widget',
 'github:roland0511/dsh-marktext',
 'github:ebony-vinyl/dsh-our-free-model',
 'github:alchaincyf/huashu-design',
 'github:mrfeng-rancheng/dsh-ctxfold',
 'github:aaayeaaa-p1ws/dsh-plugin-auto-update',
 'github:jorinyang/dsh-clawshell',
]

def copy_store(src,out):
    if out.exists(): shutil.rmtree(out)
    out.mkdir(parents=True)
    for d in ('home','web-backend'):
        shutil.copytree(src/d,out/d,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))
    if (src/'NOW').exists(): shutil.copy2(src/'NOW',out/'NOW')

def package_name(profile,spec):
    pkg=json.loads((profile/'package.json').read_text())
    deps=pkg.get('dependencies',{})
    # Exact dependency value is the spec; fall back to basename matching.
    for name,value in deps.items():
        if value==spec: return name
    tail=spec.rsplit('/',1)[-1].lower()
    for name in deps:
        if name.rsplit('/',1)[-1].lower()==tail: return name
    raise RuntimeError(f'cannot find dependency for {spec}')

def install(out,specs):
    profile=out/'home/profiles/desktop'
    log=(out/'install.log').open('w')
    installed=[]
    for spec in specs:
        before=set(json.loads((profile/'package.json').read_text()).get('dependencies',{}))
        cmd=['pnpm','add','--ignore-scripts','--store-dir',str(STORE),'--config.fetch-retries=1',spec]
        print('+',' '.join(cmd),file=log,flush=True)
        result=subprocess.run(cmd,cwd=profile,stdout=log,stderr=subprocess.STDOUT,text=True,timeout=600)
        if result.returncode:
            raise RuntimeError(f'pnpm add failed for {spec}; see {out}/install.log')
        pkg=json.loads((profile/'package.json').read_text())
        added=[name for name in pkg.get('dependencies',{}) if name not in before]
        if len(added)!=1:
            raise RuntimeError(f'{spec}: expected one direct dependency, got {added}')
        name=added[0]
        meta_path=profile/'node_modules'/name/'package.json'
        meta=json.loads(meta_path.read_text())
        if not (isinstance(meta.get('dsh'),dict) and meta['dsh'].get('bundle') is not None):
            raise RuntimeError(f'{spec}: installed {name} but it declares no dsh.bundle')
        bundles=pkg.setdefault('dsh',{}).setdefault('profile',{}).setdefault('bundles',[])
        if name not in bundles: bundles.append(name)
        (profile/'package.json').write_text(json.dumps(pkg,indent=2)+'\n')
        installed.append((name,meta.get('version'),spec))
        print(f'installed {name}@{meta.get("version")} from {spec}',flush=True)
    log.close()
    return installed

def finish(out,installed):
    cohort={name:{'version':version,'spec':spec} for name,version,spec in installed}
    (out/'plugin-cohort.json').write_text(json.dumps(cohort,indent=2)+'\n')

if ROOT.exists(): shutil.rmtree(ROOT)
ROOT.mkdir()
zero=ROOT/'count-0'
copy_store(SRC,zero)
finish(zero,[])
five=ROOT/'count-5'
copy_store(SRC,five)
inst5=install(five,FIRST5)
finish(five,inst5)
twenty=ROOT/'count-20'
copy_store(five,twenty)
inst20=inst5+install(twenty,NEXT15)
finish(twenty,inst20)
print('prepared',zero,five,twenty)
