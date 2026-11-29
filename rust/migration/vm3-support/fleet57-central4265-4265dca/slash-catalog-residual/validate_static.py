#!/usr/bin/env python3
"""Exact-source static validation for fleet57 slash-catalog-residual."""
import hashlib, json, subprocess, pathlib, re
from datetime import datetime, timezone

CAND='4265dcaee0524760e053106a80a1dab890e3831f'
PREV='71192adb8480ad4c6102f808a241edc620829e61'  # immediate complete fleet56 baseline candidate
FLEET54='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/slash-catalog-residual')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(repo,*args,check=True):
    p=subprocess.run(['git','-C',repo,*args],text=True,capture_output=True)
    if check and p.returncode: raise RuntimeError(p.stderr)
    return p.stdout
def show(commit,path,repo=RUST): return git(repo,'show',f'{commit}:{path}')
def blob(commit,path):
    p=subprocess.run(['git','-C',RUST,'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
    return p.stdout.strip() if p.returncode==0 else None
def numbered(src,a,b):
    ls=src.splitlines()
    return '\n'.join(f'{i:6d}\t{ls[i-1]}' for i in range(a,min(b,len(ls))+1))
def extract_fn(src,name):
    i=src.index('fn '+name)
    j=src.index('{',i); depth=0
    for k in range(j,len(src)):
        if src[k]=='{': depth+=1
        elif src[k]=='}':
            depth-=1
            if depth==0: return src[i:k+1]
    raise ValueError(name)
def grep_lines(src,pat):
    rx=re.compile(pat)
    return [{'line':i,'text':s} for i,s in enumerate(src.splitlines(),1) if rx.search(s)]
def find_line(src,needle):
    for i,s in enumerate(src.splitlines(),1):
        if needle in s: return i
    raise KeyError(needle)
def excerpt_around(path,src,needle,before,after,title=None):
    line=find_line(src,needle)
    a=max(1,line-before); b=line+after
    return {'title':title or needle,'path':path,'needle':needle,'anchor_line':line,'start':a,'end':b,'text':numbered(src,a,b)}

def main():
    ART.mkdir(parents=True,exist_ok=True)
    oracle_head=git(ORACLE,'rev-parse','HEAD').strip()
    main=show(CAND,'rust/apps/dsh-gpui/src/main.rs')
    prev_main=show(PREV,'rust/apps/dsh-gpui/src/main.rs')
    fleet54_main=show(FLEET54,'rust/apps/dsh-gpui/src/main.rs')
    cargo=show(CAND,'rust/apps/dsh-gpui/Cargo.toml')
    fn_names=['ensure_command_catalog','ensure_skill_catalog','pick_command_candidate','command_menu_overlay','toggle_composer_command_menu']
    fns=[]
    for name in fn_names:
        old=extract_fn(prev_main,name); cur=extract_fn(main,name); f54=extract_fn(fleet54_main,name)
        fns.append({'function':name,'fleet54_sha256':hashlib.sha256(f54.encode()).hexdigest(),'fleet56_71192adb_sha256':hashlib.sha256(old.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(cur.encode()).hexdigest(),'byte_identical_to_fleet56_71192adb':cur==old,'byte_identical_to_fleet54':cur==f54,'bytes':len(cur)})
    unit_paths=[
      'rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml',
      'rust/crates/client/ui-commands/src/units/u144b/mod.rs',
      'rust/crates/client/ui-commands/src/units/u144b/catalog.rs',
      'rust/crates/client/ui-commands/src/units/u144b/directory.rs',
      'rust/crates/client/ui-commands/src/units/u144b/popup.rs',
      'rust/crates/client/ui-commands/src/units/u144b/surface.rs',
      'rust/crates/client/ui-commands/src/units/u144b/skill_menu.rs',
      'rust/crates/util/text-search/src/units/u078a/mod.rs',
      'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',
      'rust/crates/interaction/commands/src/units/u007c/types.rs',
      'rust/apps/web/src/backend.rs']
    units=[]
    for p in unit_paths:
        units.append({'path':p,'fleet56_71192adb_blob':blob(PREV,p),'candidate_blob':blob(CAND,p),'byte_identical_to_fleet56_71192adb':blob(PREV,p)==blob(CAND,p)})
    patterns={
      'popup_integration':r'u144b|InputTriggerController|popupSelect|popup_select|dsh_client_ui_commands|dsh-client-ui-commands',
      'definition_identity':r'definition_id|definitionId',
      'client_file_or_model_rows':r'name:\s*"file"|name:\s*"model"|paperclip-outline|data-outline|IconPaperclip|IconData',
      'commands_change_or_preset_selected':r'commands/change|agent-preset/selected',
      'connection_reset':r'connection/reset',
      'hardcoded_exact_command_names':r'"goal"\s*\|\s*"plan"\s*\|\s*"feedback"\s*\|\s*"compact"\s*\|\s*"permission"\s*\|\s*"export"',
    }
    grep={}
    for key,pat in patterns.items(): grep[key]={'pattern':pat,'count':len(grep_lines(main,pat)),'matches':grep_lines(main,pat)[:20]}
    exact=[]
    for key in sorted(grep):
        exact.append(f'## {key}: count={grep[key]["count"]}')
        exact.extend(f'{m["line"]}: {m["text"]}' for m in grep[key]['matches'])
    (ART/'exact-source-grep.txt').write_text('\n'.join(exact)+'\n')
    (ART/'gpui-popup-grep.txt').write_text('pattern='+patterns['popup_integration']+'\ncount='+str(grep['popup_integration']['count'])+'\n')

    backend=show(CAND,'rust/apps/web/src/backend.rs')
    cmdtypes=show(CAND,'rust/crates/interaction/commands/src/units/u007c/types.rs')
    anchors=[
      ('rust/apps/dsh-gpui/src/main.rs',main,'struct NativeCommandDescriptor',1,8,'NativeCommandDescriptor drops definitionId'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'fn ensure_command_catalog',0,36,'ensure_command_catalog fetch-once caches empty failure'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'fn ensure_skill_catalog',0,32,'ensure_skill_catalog fetch-once unwrap_or_default'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'fn pick_command_candidate',0,28,'pick_command_candidate hand-rolled insert-or-execute'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'fn command_menu_overlay',0,139,'command_menu_overlay position/localization/filter/sort/icons/skeleton'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'fn toggle_composer_command_menu',0,26,'toggle_composer_command_menu mutates draft'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'let trigger_hit = detect_trigger',0,10,'slash trigger always GuardTier Plain'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'blocked: false',16,3,'InputBarFacts blocked false'),
      ('rust/apps/dsh-gpui/src/main.rs',main,'let loading = self.command_catalog_loading.contains(key)',3,36,'aggregate skill merge and same-name drop'),
      ('rust/apps/web/src/backend.rs',backend,'register_unary(&mut dispatcher, "commands", "list"',3,17,'commands/list live registry'),
      ('rust/crates/interaction/commands/src/units/u007c/types.rs',cmdtypes,'pub struct CommandDescriptor',0,15,'backend wire descriptor carries definitionId'),
    ]
    exs=[]; keylines={}
    for path,src,needle,b,a,title in anchors:
        ex=excerpt_around(path,src,needle,b,a,title); exs.append(ex); keylines[title]=f'{path}:{ex["anchor_line"]}'
    cargo_deps='\n'.join(x for x in cargo.splitlines() if 'ui-commands' in x or 'ui-input-trigger' in x or 'text-search' in x or 'ui-model-selection' in x)
    exs.append({'title':'GPUI Cargo dependency evidence','path':'rust/apps/dsh-gpui/Cargo.toml','anchor_line':None,'start':None,'end':None,'text':cargo_deps or '(no matching dependencies)'})
    (ART/'candidate-main-excerpts.txt').write_text('\n\n'.join(f'=== {x["title"]} {x["path"]}:{x["start"]}-{x["end"]}\n{x["text"]}' if x['start'] else f'=== {x["title"]}\n{x["text"]}' for x in exs)+'\n')

    surface=show(CAND,'rust/crates/client/ui-commands/src/units/u144b/surface.rs')
    skillmenu=show(CAND,'rust/crates/client/ui-commands/src/units/u144b/skill_menu.rs')
    uanchors=[
      ('rust/crates/client/ui-commands/src/units/u144b/surface.rs',surface,'pub struct HostDescriptor',0,30,'u144b HostDescriptor carries definition id'),
      ('rust/crates/client/ui-commands/src/units/u144b/surface.rs',surface,'detailed_candidates',0,80,'u144b detailed candidates canonical identity/contributions'),
      ('rust/crates/client/ui-commands/src/units/u144b/skill_menu.rs',skillmenu,'pub struct SkillMenu',0,30,'u144b independent skill source/group projection'),
      ('rust/crates/client/ui-commands/src/units/u144b/skill_menu.rs',skillmenu,'slash_source_projection',0,60,'u144b independent slash projection'),
    ]
    ux=[]
    for path,src,needle,b,a,title in uanchors:
        try: ux.append(excerpt_around(path,src,needle,b,a,title))
        except KeyError: pass
    (ART/'candidate-u144b-unwired-excerpts.txt').write_text('\n\n'.join(f'=== {x["title"]} {x["path"]}:{x["start"]}-{x["end"]}\n{x["text"]}' for x in ux)+'\n')

    oracle_specs=[
      ('packages/client/ui-commands/src/client/service.ts',120,265),
      ('packages/client/ui-conversation/src/client/apply.ts',296,314),
      ('packages/client/ui-conversation/src/client/apply.ts',540,560),
      ('packages/client/ui-model-selection/src/client/index.ts',120,166),
      ('packages/client/ui-permission-presets/src/client/index.ts',180,205),
      ('packages/client/ui-commands/src/client/presentation.ts',1,90),
      ('packages/client/ui-commands/src/client/popup.ts',90,316),
      ('packages/client/ui-skill/src/client/index.ts',118,180),
      ('packages/client/ui-conversation/src/client/input/facade.ts',94,110),
      ('packages/client/ui-conversation/src/client/input/facade.ts',460,505),
      ('packages/client/ui-input-trigger/src/core/menu.ts',1,150),
      ('packages/util/text-search/src/index.ts',160,230),
      ('packages/interaction/commands/src/types.ts',50,92),
      ('packages/interaction/commands/src/builtin.ts',1,65),
    ]
    outs=[]
    for path,a,b in oracle_specs:
        src=git(ORACLE,'show',f'HEAD:{path}')
        outs.append(f'=== oracle {path}:{a}-{b}\n'+numbered(src,a,b))
    (ART/'oracle-excerpts.txt').write_text('\n\n'.join(outs)+'\n')

    diffstat=git(RUST,'diff','--stat',PREV,CAND,'--','rust/apps/dsh-gpui/Cargo.toml','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-commands','rust/crates/util/text-search','rust/crates/client/ui-input-trigger','rust/crates/interaction/commands/src/units/u007c/types.rs','rust/apps/web/src/backend.rs')
    (ART/'fleet56-to-candidate-lane.diffstat.txt').write_text(diffstat)
    checks={
      'generated_at':utc(),'candidate_commit':CAND,'fleet56_candidate_commit':PREV,'fleet54_commit':FLEET54,'oracle_repo_head':oracle_head,
      'function_comparisons':fns,'unit_blob_comparisons':units,'grep':grep,'key_candidate_lines':keylines,
      'static_interpretation':{
        'slash_product_functions_byte_identical_to_fleet56_71192adb':all(x['byte_identical_to_fleet56_71192adb'] for x in fns),
        'slash_product_functions_byte_identical_to_fleet54':all(x['byte_identical_to_fleet54'] for x in fns),
        'popup_integration_references_in_gpui':grep['popup_integration']['count'],
        'definition_identity_references_in_gpui':grep['definition_identity']['count'],
        'client_file_or_model_row_synthesis_in_gpui':grep['client_file_or_model_rows']['count'],
        'commands_change_or_preset_selected_in_gpui':grep['commands_change_or_preset_selected']['count'],
        'connection_reset_in_gpui':grep['connection_reset']['count'],
        'u144b_popup_library_still_unwired':grep['popup_integration']['count']==0,
        'note':'Production GPUI slash functions and the ported u144b/u078a/u141b units are byte-identical to immediate fleet56 candidate 71192adb; backend.rs is byte-identical to fleet56 71192adb and commands/list still reads the live registry. connection/reset is forwarded but does not invalidate catalog caches.'
      }
    }
    (ART/'static-checks.json').write_text(json.dumps(checks,indent=2,ensure_ascii=False)+'\n')
    (ART/'unit-hashes.json').write_text(json.dumps(units,indent=2)+'\n')
    print(json.dumps({'ok':True,'functions_identical_to_71192adb':checks['static_interpretation']['slash_product_functions_byte_identical_to_fleet56_71192adb'],'oracle_head':oracle_head,'keylines':keylines},indent=2))
if __name__=='__main__': main()
