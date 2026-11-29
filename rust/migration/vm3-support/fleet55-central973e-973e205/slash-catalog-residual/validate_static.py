#!/usr/bin/env python3
"""Exact-source static validation for fleet55 slash-catalog-residual."""
import hashlib, json, subprocess, pathlib, re
from datetime import datetime, timezone

CAND='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
PREV='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/slash-catalog-residual')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(repo,*args,check=True):
    p=subprocess.run(['git','-C',repo,*args],text=True,capture_output=True)
    if check and p.returncode: raise RuntimeError(p.stderr)
    return p.stdout
def show(commit,path,repo=RUST): return git(repo,'show',f'{commit}:{path}')
def blob(commit,path):
    p=subprocess.run(['git','-C',RUST,'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
    return p.stdout.strip() if p.returncode==0 else None
def lines(src,a,b):
    ls=src.splitlines()
    return '\n'.join(f'{i:6d}\t{ls[i-1]}' for i in range(a,min(b,len(ls))+1))
def extract_fn(src,name):
    needle='fn '+name
    i=src.index(needle)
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

def main():
    ART.mkdir(parents=True,exist_ok=True)
    oracle_head=git(ORACLE,'rev-parse','HEAD').strip()
    main=show(CAND,'rust/apps/dsh-gpui/src/main.rs')
    prev_main=show(PREV,'rust/apps/dsh-gpui/src/main.rs')
    cargo=show(CAND,'rust/apps/dsh-gpui/Cargo.toml')
    fn_names=['ensure_command_catalog','ensure_skill_catalog','pick_command_candidate','command_menu_overlay','toggle_composer_command_menu']
    fns=[]
    for name in fn_names:
        a=extract_fn(prev_main,name); b=extract_fn(main,name)
        fns.append({'function':name,'fleet54_sha256':hashlib.sha256(a.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(b.encode()).hexdigest(),'byte_identical_to_fleet54':a==b,'bytes':len(b)})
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
        units.append({'path':p,'fleet54_blob':blob(PREV,p),'candidate_blob':blob(CAND,p),'byte_identical_to_fleet54':blob(PREV,p)==blob(CAND,p)})
    # Exact grep facts. These are counts over the production GPUI app only unless marked.
    patterns={
      'popup_integration':r'u144b|InputTriggerController|popupSelect|popup_select|dsh_client_ui_commands|dsh-client-ui-commands',
      'definition_identity':r'definition_id|definitionId',
      'client_file_or_model_rows':r'name:\s*"file"|name:\s*"model"|paperclip-outline|data-outline|IconPaperclip|IconData',
      'commands_change_or_preset_selected':r'commands/change|agent-preset/selected',
      'connection_reset':r'connection/reset',
      'hardcoded_exact_command_names':r'"goal"\s*\|\s*"plan"\s*\|\s*"feedback"\s*\|\s*"compact"\s*\|\s*"permission"\s*\|\s*"export"',
    }
    grep={}
    for key,pat in patterns.items():
        grep[key]={'pattern':pat,'count':len(grep_lines(main,pat)),'matches':grep_lines(main,pat)[:20]}
    exact_grep=[]
    for key in sorted(grep):
        exact_grep.append(f'## {key}: count={grep[key]["count"]}')
        exact_grep.extend(f'{m["line"]}: {m["text"]}' for m in grep[key]['matches'])
    (ART/'exact-source-grep.txt').write_text('\n'.join(exact_grep)+'\n')
    (ART/'gpui-popup-grep.txt').write_text('pattern='+patterns['popup_integration']+'\ncount='+str(grep['popup_integration']['count'])+'\n'+'\n'.join(f'{m["line"]}: {m["text"]}' for m in grep['popup_integration']['matches'])+'\n')
    # Key exact candidate excerpts, deliberately small.
    excerpts=[]
    for title,a,b in [
      ('NativeCommandDescriptor drops definitionId',1329,1350),
      ('ensure_command_catalog fetch-once caches empty failure',12034,12072),
      ('ensure_skill_catalog fetch-once unwrap_or_default',12074,12101),
      ('pick_command_candidate hand-rolled insert-or-execute',12222,12243),
      ('command_menu_overlay position/localization/filter/sort/icons/skeleton',12745,12880),
      ('toggle_composer_command_menu mutates draft',13547,13572),
      ('slash trigger always GuardTier Plain',18685,18736),
      ('InputBarFacts blocked false and aggregate skill merge',18880,18980),
    ]:
        excerpts.append(f'=== {title} rust/apps/dsh-gpui/src/main.rs:{a}-{b}\n'+lines(main,a,b))
    excerpts.append('=== commands/list live registry rust/apps/web/src/backend.rs:5663-5680\n'+lines(show(CAND,'rust/apps/web/src/backend.rs'),5663,5680))
    excerpts.append('=== CommandDescriptor definitionId rust/crates/interaction/commands/src/units/u007c/types.rs:176-191\n'+lines(show(CAND,'rust/crates/interaction/commands/src/units/u007c/types.rs'),176,191))
    excerpts.append('=== GPUI Cargo dependency evidence\n'+'\n'.join(x for x in cargo.splitlines() if 'ui-commands' in x or 'ui-input-trigger' in x or 'text-search' in x or 'ui-model-selection' in x))
    (ART/'candidate-main-excerpts.txt').write_text('\n\n'.join(excerpts)+'\n')
    # Correct but unwired u144b proof excerpts.
    surface=show(CAND,'rust/crates/client/ui-commands/src/units/u144b/surface.rs')
    skillmenu=show(CAND,'rust/crates/client/ui-commands/src/units/u144b/skill_menu.rs')
    uex=[]
    for title,src,a,b in [
      ('u144b HostDescriptor carries definition id and contributions produce icon rows',surface,30,70),
      ('u144b detailed candidates use canonical identity and contribution icons',surface,236,308),
      ('u144b independent skill source/group projection',skillmenu,1,30),
      ('u144b skill rows and independent slash projection',skillmenu,114,174),
    ]: uex.append(f'=== {title}\n'+lines(src,a,b))
    (ART/'candidate-u144b-unwired-excerpts.txt').write_text('\n\n'.join(uex)+'\n')
    # Oracle excerpts with exact line numbers.
    oracle_specs=[
      ('packages/client/ui-commands/src/client/service.ts',110,265),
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
        try: src=git(ORACLE,'show',f'HEAD:{path}')
        except Exception as e: src='ERROR '+repr(e)
        outs.append(f'=== oracle {path}:{a}-{b}\n'+lines(src,a,b))
    (ART/'oracle-excerpts.txt').write_text('\n\n'.join(outs)+'\n')
    # Lane diff fleet54 -> candidate, small enough and complete for the touched lane files.
    diff=git(RUST,'diff','--unified=5',PREV,CAND,'--','rust/apps/dsh-gpui/Cargo.toml','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-commands','rust/crates/util/text-search','rust/crates/client/ui-input-trigger','rust/crates/interaction/commands/src/units/u007c/types.rs','rust/apps/web/src/backend.rs')
    (ART/'fleet54-to-candidate-lane.diff').write_text(diff)
    checks={
      'generated_at':utc(),'candidate_commit':CAND,'fleet54_commit':PREV,'oracle_repo_head':oracle_head,
      'function_comparisons':fns,'unit_blob_comparisons':units,'grep':grep,
      'key_candidate_lines':{
        'native_command_descriptor':'rust/apps/dsh-gpui/src/main.rs:1337-1341',
        'ensure_command_catalog':'rust/apps/dsh-gpui/src/main.rs:12034-12072',
        'ensure_skill_catalog':'rust/apps/dsh-gpui/src/main.rs:12074-12101',
        'pick_command_candidate':'rust/apps/dsh-gpui/src/main.rs:12222-12243',
        'command_menu_overlay':'rust/apps/dsh-gpui/src/main.rs:12745-12936 approx',
        'toggle_composer_command_menu':'rust/apps/dsh-gpui/src/main.rs:13547-13572',
        'plain_trigger_detection':'rust/apps/dsh-gpui/src/main.rs:18689-18695',
        'blocked_false':'rust/apps/dsh-gpui/src/main.rs:18880-18898',
        'skill_merge_drop_duplicates':'rust/apps/dsh-gpui/src/main.rs:18949-18979',
        'backend_commands_list_live':'rust/apps/web/src/backend.rs:5663-5680',
        'backend_definition_id':'rust/crates/interaction/commands/src/units/u007c/types.rs:176-191'
      },
      'static_interpretation':{
        'slash_product_functions_byte_identical_to_fleet54':all(x['byte_identical_to_fleet54'] for x in fns),
        'popup_integration_references_in_gpui':grep['popup_integration']['count'],
        'definition_identity_references_in_gpui':grep['definition_identity']['count'],
        'client_file_or_model_row_synthesis_in_gpui':grep['client_file_or_model_rows']['count'],
        'commands_change_or_preset_selected_in_gpui':grep['commands_change_or_preset_selected']['count'],
        'connection_reset_in_gpui':grep['connection_reset']['count'],
        'note':'connection/reset is newly forwarded by the post-fleet54 host-event bridge, but apply_host_event only resets goal state; catalog caches are not invalidated.'
      }
    }
    (ART/'static-checks.json').write_text(json.dumps(checks,indent=2,ensure_ascii=False)+'\n')
    (ART/'unit-hashes.json').write_text(json.dumps(units,indent=2)+'\n')
    print(json.dumps({'ok':True,'functions_identical':checks['static_interpretation']['slash_product_functions_byte_identical_to_fleet54'],'oracle_head':oracle_head},indent=2))
if __name__=='__main__': main()
