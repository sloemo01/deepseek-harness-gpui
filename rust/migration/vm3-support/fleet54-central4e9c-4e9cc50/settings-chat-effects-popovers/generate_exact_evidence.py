#!/usr/bin/env python3
"""Fleet54 exact-candidate evidence generation; read-only git object access only."""
import json, subprocess, pathlib, time, hashlib, os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/settings-chat-effects-popovers')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
PRIOR='6839679c8d6163bd9a392e397c242a1b385b661f'
F45='94dca89161d346718661593dcac0d0b06be36273'
ORACLE_COMMIT='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def run(cmd):
 r=subprocess.run(cmd,text=True,capture_output=True)
 return {'cmd':' '.join(map(str,cmd)),'returncode':r.returncode,'stdout':r.stdout[-4000:],'stderr':r.stderr[-2000:]}
def show(repo,commit,path): return subprocess.check_output(['git','-C',str(repo),'show',f'{commit}:{path}'],text=True)
def rev(repo,spec):
 r=subprocess.run(['git','-C',str(repo),'rev-parse',spec],text=True,capture_output=True)
 return r.stdout.strip() if r.returncode==0 else None
def rust(path): return show(RUST,CAND,path)
def oracle(path): return show(ORACLE,ORACLE_COMMIT,path)
def excerpt(out,src,path,ranges,commit):
 lines=src.splitlines(); chunks=[]
 for a,b in ranges:
  chunks.append(f'-- {path}:{a}-{b} at {commit}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
 (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')
for d in ['excerpts','static','logs','runtime','screenshots']: (ART/d).mkdir(parents=True,exist_ok=True)
commands=[]
# Binary/manifest verification (no launch here).
manifest=json.loads(pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json').read_text())
verify={'generated_at':utc(),'manifest':manifest,'files':{},'exact_candidate':manifest.get('candidate_commit')==CAND}
for name,meta in manifest.get('files',{}).items():
 p=pathlib.Path(manifest['target_dir'])/'release'/name
 if not p.exists(): p=pathlib.Path(manifest['target_dir'])/name
 rec={'path':str(p),'exists':p.exists()}
 if p.exists():
  data=p.read_bytes(); rec.update({'sha256':hashlib.sha256(data).hexdigest(),'size':len(data),'sha256_matches':hashlib.sha256(data).hexdigest()==meta.get('sha256'),'size_matches':len(data)==meta.get('size'),'mtime_epoch':p.stat().st_mtime,'mtime_local':time.strftime('%Y-%m-%dT%H:%M:%S%z',time.localtime(p.stat().st_mtime))})
 verify['files'][name]=rec
(ART/'runtime'/'binary-verification.json').write_text(json.dumps(verify,indent=1))
# Exact excerpts with current candidate line anchors.
main=rust('rust/apps/dsh-gpui/src/main.rs')
excerpt('rust-main-settings-writers-and-mirroring.txt',main,'rust/apps/dsh-gpui/src/main.rs',[(5910,5954),(7588,7757),(7895,7928),(13420,13435),(18948,18958)],CAND)
excerpt('rust-main-settings-general-composition.txt',main,'rust/apps/dsh-gpui/src/main.rs',[(17908,18279)],CAND)
excerpt('rust-main-production-transcript.txt',main,'rust/apps/dsh-gpui/src/main.rs',[(19785,19830),(19977,20090)],CAND)
for fname,path,ranges in [
 ('rust-transcript-production-typography.txt','rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(1855,1930),(2100,2130)]),
 ('rust-markdown-adapter.txt','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(35,58),(224,276),(392,416)]),
 ('rust-primitive-markdown.txt','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',[(678,690),(735,745),(1015,1045)]),
 ('rust-transcript-preference-row.txt','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',[(164,263)]),
 ('rust-enter-behavior-row.txt','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',[(43,84),(95,190)]),
 ('rust-theme-font-rows.txt','rust/crates/client/ui-theme/src/units/u138a/rows.rs',[(256,339)]),
 ('rust-permission-view.txt','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',[(165,228),(231,310),(396,540),(593,835)]),
 ('rust-policy-aware-unwired-view.txt','rust/crates/client/ui-chat/src/units/u115a/view.rs',[(151,181),(1803,1845)])]:
 excerpt(fname,rust(path),path,ranges,CAND)
for fname,path,ranges in [
 ('oracle-presentation-policy.txt','packages/client/ui-chat/src/client/presentation-policy.ts',[(1,110)]),
 ('oracle-transcript-view.txt','packages/client/ui-chat/src/client/transcript-view.ts',[(1,90)]),
 ('oracle-chat-apply.txt','packages/client/ui-chat/src/client/apply.ts',[(155,225),(292,310)]),
 ('oracle-theme-presenter.txt','packages/client/ui-layout/src/client/theme-presenter.ts',[(75,100)]),
 ('oracle-gradient-markdown.txt','packages/client/ui-theme/src/styles/gradient-shadow-text.css',[(90,104),(174,182)]),
 ('oracle-preference-menu.txt','packages/client/ui-chat/src/client/settings/PreferenceRow.tsx',[(1,60)]),
 ('oracle-menu-semantics.txt','packages/client/ui-primitives/src/Menu.tsx',[(105,135)]),
 ('oracle-use-modal-layer.txt','packages/client/ui-primitives/src/useModalLayer.ts',[(62,110)]),
 ('oracle-font-family-row.txt','packages/client/ui-theme/src/client/FontFamilyRow.tsx',[(35,64)]),
 ('oracle-permission-index.txt','packages/client/ui-permission-presets/src/client/index.ts',[(160,205)]),
 ('oracle-permission-row.txt','packages/client/ui-permission-presets/src/client/PermissionRow.tsx',[(58,72)]),
 ('oracle-performance-row.txt','packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx',[(31,45)]),
 ('oracle-link-row.txt','packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx',[(30,46)])]:
 excerpt(fname,oracle(path),path,ranges,ORACLE_COMMIT)
# Mechanical grep evidence.
def gitgrep(pattern,paths):
 cmd=['git','-C',str(RUST),'grep','-n','-E',pattern,CAND,'--']+paths
 return run(cmd)
greps={
 'policy_wiring':gitgrep('render_chat|ChatChrome|presentation_policy',['rust/apps/dsh-gpui','rust/crates/client/ui-chat/src']),
 'popupselect':gitgrep('popupSelect|command[.]decorate',['rust/apps/dsh-gpui','rust/crates/client/ui-permission-presets','rust/crates/client/ui-conversation']),
 'transcript_settings_consumption':gitgrep('transcript_mode|collapse_timing|folded_replies',['rust/apps/dsh-gpui/src/main.rs']),
}
(ART/'logs'/'exact-git-grep.json').write_text(json.dumps({'generated_at':utc(),'candidate':CAND,'greps':greps},indent=1))
# Continuity by exact blob.
paths=['rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-chat/src/units/u116a/presentation_policy.rs','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs','rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','rust/crates/client/ui-core/src/chat/locale_data.rs','rust/crates/client/ui-settings-general/src/units/u158a/locales.rs','rust/crates/client/ui-theme/src/units/u138a/locales.rs','rust/crates/client/ui-theme/src/units/u138a/rows.rs','rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs','rust/crates/client/ui-action-cards/src/units/u142a/copy.rs','rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs','rust/crates/client/ui-conversation/src/units/u117a/locales.rs','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs']
rows=[]
for p in paths:
 rows.append({'path':p,'fleet45_blob':rev(RUST,f'{F45}:{p}'),'fleet53_blob':rev(RUST,f'{PRIOR}:{p}'),'candidate_blob':rev(RUST,f'{CAND}:{p}'),'same_as_fleet53':rev(RUST,f'{PRIOR}:{p}')==rev(RUST,f'{CAND}:{p}')})
(ART/'static'/'scoped-blob-equality.json').write_text(json.dumps({'generated_at':utc(),'candidate':CAND,'fleet53':PRIOR,'rows':rows},indent=1))
# Correct row order analysis.
row_order={
 'generated_at':utc(),'method':'exact candidate construction order plus oracle slot registration inspection',
 'oracle_slot_order':[{'id':'permission','order':-20},{'id':'language','order':0},{'id':'appearance','order':10},{'id':'font-size','order':11},{'id':'transcript-view','order':12},{'id':'developer-tools','order':15},{'id':'shortcuts','order':16},{id:'link-opening','order':17} if False else {'id':'link-opening','order':17},{'id':'composer-enter','order':20},{'id':'performance-usage','order':30},{'id':'action-cards','order':40},{'id':'session-log-deepseek','order':90},{'id':'desktop-update-channel','order':95},{'id':'current-version','order':100}],
 'candidate_visual_groups':[
  {'group':'general.group.general','rows':['language','appearance','font-settings'],'refs':['rust/apps/dsh-gpui/src/main.rs:18045-18056']},
  {'group':'general.group.display','rows':['permission','transcript-view/collapse/folded-replies','action-cards (when served)','developer-tools','performance-usage'],'refs':['rust/apps/dsh-gpui/src/main.rs:17908-17947','18057','18197-18229']},
  {'group':'general.group.interaction','rows':['composer-enter','link-opening','shortcuts'],'refs':['rust/apps/dsh-gpui/src/main.rs:18113-18154','18229']},
  {'group':'general.group.data','rows':['session-log-deepseek (when served)'],'refs':['rust/apps/dsh-gpui/src/main.rs:18231-18259']},
  {'group':'general.group.updates','rows':['desktop-update-channel','current-version'],'refs':['rust/apps/dsh-gpui/src/main.rs:18261-18279']}],
 'oracle_refs':['packages/client/ui-permission-presets/src/client/index.ts:171-172 order -20','packages/client/locale/src/client/index.ts:624-625 order 0','packages/client/ui-theme/src/client/index.ts:632-642 orders 10/11','packages/client/ui-chat/src/client/apply.ts:176-177,203-204,214-215 orders 12/17/30','packages/client/ui-conversation/src/client/apply.ts:197-198 order 20','packages/client/ui-shortcuts/src/client/index.ts:43 order 16'],
 'status':'fail','failure':'candidate inserts five non-oracle group headings and permutes oracle order: language/appearance/font precede permission; composer-enter precedes link-opening and shortcuts; performance is grouped before interaction rows'
}
(ART/'row-order.json').write_text(json.dumps(row_order,indent=1))
# Corrected probes.
probes={
 'generated_at':utc(),'candidate':CAND,
 'probes':{
  'policy_aware_view_exists_but_no_shell_reference': 'render_chat' not in main and 'ChatChrome' not in main,
  'transcript_settings_only_mirror_rows': all(x in main for x in ['view.mode = transcript_mode','view.collapse_timing = collapse_timing','view.folded_replies = folded_replies']),
  'transcript_user_fixed_14_22': 'text_size(px(14.0))' in rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs') and 'line_height(px(22.0))' in rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs'),
  'assistant_markdown_handler_none': 'markdown_document(text, None, cx)' in rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs'),
  'font_fallback_first_only': '.split(\',\')\n            .next()' in main,
  'transcript_direct_rpc_no_revision': 'transcript_bridge.spawn_rpc' in main and 'json!([{ "op": "set", "path": [key], "value": value }])' in main,
  'enter_direct_rpc_no_revision': 'enter_bridge.spawn_rpc' in main and 'json!([{ "op": "set", "path": ["busyEnter"], "value": value }])' in main,
  'popupselect_absent': greps['popupselect']['stdout'].strip()=='',
  'compact_false_count': main.count('compact: false'),
  'permission_error_appended_below_row': 'display = display.child(self.permission_picker.clone())' in main and 'display = display.child(\n                    div()\n                        .py(px(6.0))' in main,
  'language_selector_mouse_only': 'settings-language-selector' in main and 'on_key_down' not in main[main.index('settings-language-selector'):main.index('let preferences = div()')],
  'enter_row_no_keydown_or_outside_dismiss': 'on_key_down' not in rust('rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs') and 'on_mouse_down_out' not in rust('rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs'),
  'transcript_row_no_keydown': 'on_key_down' not in rust('rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs'),
  'font_family_rows_static_text': 'fontFamily.placeholder' in rust('rust/crates/client/ui-theme/src/units/u138a/rows.rs') and 'Editor' not in rust('rust/crates/client/ui-theme/src/units/u138a/rows.rs'),
 }}
(ART/'static'/'defect-probes.json').write_text(json.dumps(probes,indent=1))
# Commands log.
cmds=['cat /Users/devin/dsh-fleet54-runtime/build-manifest.json','shasum/stat verification performed by generate_exact_evidence.py','git -C /Users/devin/repos/deepseek-harness-gpui show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>','git -C /Users/devin/repos/deepseek-harness show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>','git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E <pattern> 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 -- <scoped paths>','python3 generate_static.py','python3 generate_exact_evidence.py']
(ART/'commands.txt').write_text('# Exact commands/evidence generation\n\n'+'\n'.join(cmds)+'\n')
print(json.dumps({'status':'ok','probes':probes['probes'],'binary_exact':verify['exact_candidate'],'binary_files':{k:{x:v.get(x) for x in ['sha256_matches','size_matches','exists']} for k,v in verify['files'].items()}}))
