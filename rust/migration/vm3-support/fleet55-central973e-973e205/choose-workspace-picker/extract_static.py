#!/usr/bin/env python3
"""Extract exact-candidate and oracle workspace-picker evidence without checking out either repository."""
import datetime, json, pathlib, re, shlex, subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/choose-workspace-picker')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
PRIOR='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
ORC='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def git(repo,args):
    return subprocess.check_output(['git','-C',str(repo),*args],text=True)
def blob(repo,commit,path):
    try: return git(repo,['rev-parse',f'{commit}:{path}']).strip()
    except subprocess.CalledProcessError: return None
def source(repo,commit,path):
    return git(repo,['show',f'{commit}:{path}']).splitlines()
def numbered(repo,commit,path,ranges):
    lines=source(repo,commit,path)
    out=[f'### {path} @ {commit}']
    for a,b,label in ranges:
        out.append(f'--- {label} lines {a}-{b}')
        for n in range(a,min(b,len(lines))+1): out.append(f'{n}:{lines[n-1]}')
    return '\n'.join(out)

def grep(commit,pattern,paths):
    cmd=['git','-C',str(RUST),'grep','-n','-E',pattern,commit,'--',*paths]
    r=subprocess.run(cmd,text=True,capture_output=True)
    return {'command':shlex.join(cmd),'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr}

candidate_ranges={
'rust/apps/dsh-gpui/src/main.rs':[
 (4534,4546,'workspace picker shell fields'),(5084,5092,'composer workspace request route'),(5294,5302,'hero gesture route'),
 (6162,6170,'initial picker state'),(10658,10686,'close drawer surface'),(10904,11014,'close/project/toggle/add workspace picker'),
 (11164,11182,'transient workspace notice'),(14770,14778,'outside handler: sidebar more menu'),(15638,15646,'outside handler: terminal rename'),
 (16328,16336,'outside handler: terminal shell menu'),(16587,16595,'outside handler: right more menu'),(19184,19194,'outside handler: project menu'),
 (18842,18929,'composer placeholder and inert/workspace-trigger facts'),(11960,11966,'new session focuses editor'),(19620,19705,'hero chip/picker/preset composition'),(20635,20667,'root key and mouse handlers')],
'rust/crates/client/ui-workspace/src/units/u163a/view.rs':[
 (540,620,'picker construction focus query subscription and dead busy setter'),(627,666,'pinned plus footer'),(670,705,'suffixes and search keys'),
 (707,755,'render search rows empty state footer'),(764,806,'unused folder error dialog renderer')],
'rust/crates/client/ui-workspace/src/units/u163a/locales.rs':[(246,260,'English picker copy')],
'rust/crates/client/ui-core/src/states.rs':[(14,25,'default workspace display title helper'),(63,110,'oracle picker decision helper'),(207,216,'oracle hero chip title helper')],
'rust/crates/client/ui-core/src/workspace/text_search.rs':[(98,122,'subsequence implementation'),(164,213,'case preparation and folded search')],
'rust/crates/ui-prelude/src/composer_view.rs':[(36,45,'placeholder constructor'),(86,160,'enter and vertical key behavior')],
'rust/crates/ui-prelude/src/navigation.rs':[(21,27,'picker row constants'),(190,213,'replace rows and focus current'),(229,276,'focus handles and row keys'),(279,335,'row click/render and six-row height'),(375,408,'keyboard command table'),(410,441,'row base geometry'),(499,520,'workspace choice row geometry')],
'rust/crates/ui-prelude/src/panel.rs':[(55,89,'workspace picker panel geometry')],
'rust/crates/client/ui-conversation/src/units/u117c/hero.rs':[(30,80,'workspace chip'),(160,194,'unused hero workspace row helper')],
'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs':[(152,166,'input bar inert workspace trigger derivation'),(833,879,'placeholder and trigger input'),(910,957,'card trigger click and geometry')],
'rust/crates/client/ui-conversation/src/units/u117c/session.rs':[(410,425,'cwd workspace label'),(470,515,'oracle chip title resolution helper')],
}
oracle_ranges={
'packages/client/ui-workspace/src/client/WorkspacePicker.tsx':[(80,153,'busy rows titles search indexing'),(162,194,'adoption error and auto-add'),(197,259,'flow owner picker render loading modal')],
'packages/client/ui-primitives/src/Menu.tsx':[(100,103,'menu button enumeration'),(340,420,'focus capture autofocus outside close escape'),(431,497,'tab and search arrow keyboard contract'),(559,631,'rows footer search field render')],
'packages/client/ui-primitives/src/Menu.module.css':[(28,65,'menu width anchoring viewport fallback'),(147,198,'viewport footer search status geometry'),(204,225,'row geometry'),(284,298,'icon check geometry')],
'packages/client/ui-primitives/src/SearchField.module.css':[(1,17,'search field geometry')],
'packages/client/ui-primitives/src/SearchField.tsx':[(22,35,'oracle search input implementation')],
'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx':[(82,121,'pending pick clearing and chip title resolution'),(123,147,'hero workspace row composition'),(150,176,'inert composer workspace trigger posture')],
'packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css':[(148,177,'workspace chip hover/open fill')],
'packages/api/workspace-controller/src/default-workspace.ts':[(16,30,'default workspace display title')],
'packages/client/ui-conversation/tests/input-bar.client.spec.tsx':[(1820,1837,'workspace capsule repeat request and outside-close race expectation')],
'packages/util/text-search/src/index.ts':[(71,101,'word starts strip fold'),(183,210,'case-preserving fuzzy word-start search')],
'packages/client/ui-workspace/src/client/WorkspacePicker.module.css':[(23,41,'title/path suffix geometry')],
}

def parse_hunks(diff):
    hunks=[]
    for line in diff.splitlines():
        m=re.match(r'@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@',line)
        if m: hunks.append({'old_start':int(m.group(1)),'old_count':int(m.group(2) or 1),'new_start':int(m.group(3)),'new_count':int(m.group(4) or 1),'header':line})
    return hunks

def overlaps(h,lo,hi):
    start=h['old_start']; end=start+max(h['old_count'],1)-1
    return start<=hi and end>=lo

def main():
    (ART/'candidate-excerpts.txt').write_text('\n\n'.join(numbered(RUST,CAND,p,r) for p,r in candidate_ranges.items())+'\n')
    (ART/'oracle-excerpts.txt').write_text('\n\n'.join(numbered(ORACLE,ORC,p,r) for p,r in oracle_ranges.items())+'\n')
    paths=list(candidate_ranges)
    blobcmp={}
    for p in paths:
        old,new=blob(RUST,PRIOR,p),blob(RUST,CAND,p)
        blobcmp[p]={'fleet54_blob':old,'candidate_blob':new,'unchanged_since_fleet54':old==new}
    diff=git(RUST,['diff','--unified=0',f'{PRIOR}..{CAND}','--','rust/apps/dsh-gpui/src/main.rs'])
    hunks=parse_hunks(diff)
    # fleet54 line coordinates for the regions whose evidence is revalidated here.
    regions={'workspace_picker_close_project_toggle_add':(10953,11063),'workspace_notice':(11214,11230),'composer_placeholder_inert':(18891,18974),'hero_workspace_composition':(19665,19751),'root_mouse_handlers':(20642,20713)}
    region_results={k:{'fleet54_line_range':v,'overlapping_diff_hunks':[h for h in hunks if overlaps(h,*v)],'unchanged_by_diff_hunk_overlap':not any(overlaps(h,*v) for h in hunks)} for k,v in regions.items()}
    negative={
      'main derive/display helper references':grep(CAND,'hero_workspace_chip_title|workspace_display_title|derive_workspace_picker',['rust/apps/dsh-gpui/src/main.rs']),
      'production set_add_busy callers':grep(CAND,'set_add_busy\\s*\\(',paths),
      'replace_choices references':grep(CAND,'replace_choices',['rust']),
      'workspace picker outside close':grep(CAND,'workspace_picker[^\\n]*on_mouse_down_out|on_mouse_down_out[^\\n]*workspace_picker',['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-workspace/src/units/u163a/view.rs']),
      'all main on_mouse_down_out sites':grep(CAND,'on_mouse_down_out',['rust/apps/dsh-gpui/src/main.rs']),
      'pending workspace id references':grep(CAND,'pending_workspace_id',['rust/apps/dsh-gpui/src/main.rs']),
      'placeholder workspace or chip resolver in main':grep(CAND,'placeholder\\.workspace|resolve_workspace_chip_title',['rust/apps/dsh-gpui/src/main.rs']),
    }
    mech={'generated_at':datetime.datetime.now(datetime.UTC).isoformat(),'candidate_commit':CAND,'prior_fleet54_commit':PRIOR,'oracle_commit':ORC,'blob_comparison':blobcmp,'main_diff_hunk_count':len(hunks),'main_diff_hunks':hunks,'workspace_relevant_main_regions':region_results,'grep_evidence':negative}
    (ART/'mechanical-diff.json').write_text(json.dumps(mech,indent=2,sort_keys=True))
    txt=[]
    for name,res in negative.items():
        txt.append(f'## {name}\n$ {res["command"]}\nexit={res["exit"]}\n{res["stdout"] or "<no stdout>"}\n')
    txt.append('## blob comparison\n'+json.dumps(blobcmp,indent=2,sort_keys=True))
    txt.append('## main workspace-region diff overlap\n'+json.dumps(region_results,indent=2,sort_keys=True))
    (ART/'static-grep-evidence.txt').write_text('\n'.join(txt))
    print(json.dumps({'candidate_excerpt_bytes':(ART/'candidate-excerpts.txt').stat().st_size,'oracle_excerpt_bytes':(ART/'oracle-excerpts.txt').stat().st_size,'main_diff_hunk_count':len(hunks),'regions':{k:v['unchanged_by_diff_hunk_overlap'] for k,v in region_results.items()}},sort_keys=True))
if __name__=='__main__': main()
