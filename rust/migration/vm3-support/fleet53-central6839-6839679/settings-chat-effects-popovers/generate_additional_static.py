#!/usr/bin/env python3
import json, subprocess, pathlib, time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/settings-chat-effects-popovers')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND='6839679c8d6163bd9a392e397c242a1b385b661f'
F51='c9ff5b7565c004d124b2c523119c712b01256938'
F45='94dca89161d346718661593dcac0d0b06be36273'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def show(repo,spec):
    return subprocess.run(['git','-C',str(repo),'show',spec],text=True,capture_output=True,check=True).stdout
def revparse(repo,spec):
    r=subprocess.run(['git','-C',str(repo),'rev-parse',spec],text=True,capture_output=True)
    return r.stdout.strip() if r.returncode==0 else None
def excerpt(out,repo,commit,path,ranges):
    lines=show(repo,f'{commit}:{path}').splitlines()
    chunks=[]
    for a,b in ranges:
        chunks.append(f'-- {path}:{a}-{b} at {commit}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
    (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')
(ART/'excerpts').mkdir(exist_ok=True)
excerpt('rust-main-general-settings-composition.txt',RUST,CAND,'rust/apps/dsh-gpui/src/main.rs',[(17942,18400)])
excerpt('rust-main-settings-persistence-candidate.txt',RUST,CAND,'rust/apps/dsh-gpui/src/main.rs',[(6003,6047),(7717,7753),(7829,7874),(18235,18310),(19065,19078)])
excerpt('rust-main-transcript-production-candidate.txt',RUST,CAND,'rust/apps/dsh-gpui/src/main.rs',[(19776,19830),(20042,20088)])
excerpt('rust-transcript-production-typography-candidate.txt',RUST,CAND,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(1870,1927)])
excerpt('rust-markdown-view-candidate.txt',RUST,CAND,'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(35,56),(224,274),(392,416)])
excerpt('rust-transcript-view-row-candidate.txt',RUST,CAND,'rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',[(164,263),(292,326)])
excerpt('rust-enter-behavior-row-candidate.txt',RUST,CAND,'rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',[(95,190)])
excerpt('rust-theme-font-rows-candidate.txt',RUST,CAND,'rust/crates/client/ui-theme/src/units/u138a/rows.rs',[(256,339)])
excerpt('oracle-preference-menu.txt',ORACLE,'HEAD','packages/client/ui-chat/src/client/settings/PreferenceRow.tsx',[(1,60)])
excerpt('oracle-menu-semantics.txt',ORACLE,'HEAD','packages/client/ui-primitives/src/Menu.tsx',[(105,135)])
excerpt('oracle-link-performance-rows.txt',ORACLE,'HEAD','packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx',[(30,46)])
# Append performance in a separate file because excerpt helper is one path per file.
excerpt('oracle-performance-row.txt',ORACLE,'HEAD','packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx',[(31,45)])
excerpt('oracle-font-family-row.txt',ORACLE,'HEAD','packages/client/ui-theme/src/client/FontFamilyRow.tsx',[(35,64)])
# Blob continuity with closest prior lane and fleet45 baseline.
paths=['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs','rust/crates/client/ui-theme/src/units/u138a/rows.rs','rust/crates/client/ui-settings-general/src/units/u158a/locales.rs']
rows=[]
for p in paths:
    rows.append({'path':p,'fleet45_blob':revparse(RUST,f'{F45}:{p}'),'fleet52_blob':revparse(RUST,f'{F51}:{p}'),'candidate_blob':revparse(RUST,f'{CAND}:{p}'),'same_as_fleet52':revparse(RUST,f'{F51}:{p}')==revparse(RUST,f'{CAND}:{p}')})
(ART/'static/scoped-blob-equality-fleet52.json').write_text(json.dumps({'generated_at':utc(),'candidate':CAND,'fleet52':F51,'rows':rows},indent=1))
# Accurate composition/order analysis, not the older monotonic-line heuristic.
row_order={
 'generated_at':utc(),
 'method':'exact candidate git show plus oracle slot registration inspection',
 'oracle_slot_order':[
  {'id':'permission','order':-20},{'id':'language','order':0},{'id':'appearance','order':10},{'id':'font-size','order':11},{'id':'transcript-view','order':12},{'id':'developer-tools','order':15},{'id':'shortcuts','order':16},{'id':'link-opening','order':17},{'id':'composer-enter','order':20},{'id':'performance-usage','order':30},{'id':'action-cards','order':40},{'id':'session-log-deepseek','order':90},{'id':'desktop-update-channel','order':95},{'id':'current-version','order':100}],
 'candidate_visual_groups':[
  {'group':'general.group.general','rows':['language','appearance','font-settings']},
  {'group':'general.group.display','rows':['permission','transcript-view/collapse/folded-replies','action-cards (when served)','developer-tools','performance-usage']},
  {'group':'general.group.interaction','rows':['composer-enter','link-opening','shortcuts']},
  {'group':'general.group.data','rows':['session-log-deepseek (when served)']},
  {'group':'general.group.updates','rows':['desktop-update-channel','current-version']}],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:17960-17983 group helper','rust/apps/dsh-gpui/src/main.rs:18028 permission enters display before language group is emitted','rust/apps/dsh-gpui/src/main.rs:18162-18174 preferences group emitted before display/transcript','rust/apps/dsh-gpui/src/main.rs:18230-18271 interaction order enter/link/shortcut','rust/apps/dsh-gpui/src/main.rs:18341-18346 grouped display and interaction insertion'],
 'oracle_refs':['packages/client/ui-permission-presets/src/client/index.ts:163-171 order -20','packages/client/locale/src/client/index.ts:622-630 order 0','packages/client/ui-theme/src/client/index.ts:630-646 orders 10/11','packages/client/ui-chat/src/client/apply.ts:174-220 orders 12/17/30','packages/client/ui-conversation/src/client/apply.ts:195-203 order 20','packages/client/ui-shortcuts/src/client/index.ts:42-49 order 16'],
 'status':'fail',
 'failure':'candidate introduces five non-oracle group headings and permutes oracle order: language/appearance/font precede permission; enter precedes link-opening and shortcuts; performance appears inside the display group before interaction rows'
}
(ART/'row-order.json').write_text(json.dumps(row_order,indent=1))
print(json.dumps({'status':'ok','row_order':'fail','blob_rows':len(rows)}))
