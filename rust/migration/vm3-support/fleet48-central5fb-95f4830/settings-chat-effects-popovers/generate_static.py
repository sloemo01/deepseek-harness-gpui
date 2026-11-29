#!/usr/bin/env python3
"""Exact-candidate static evidence extraction; writes only small text/json artifacts."""
import json, subprocess, pathlib, hashlib, time, os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/settings-chat-effects-popovers')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND='95f4830e7a686e3877023d3e25579d64674e42f2'
F45='94dca89161d346718661593dcac0d0b06be36273'

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def run(cmd,cwd=None):
 r=subprocess.run(cmd,cwd=cwd,text=True,capture_output=True)
 return {'cmd':' '.join(map(str,cmd)),'returncode':r.returncode,'stdout':r.stdout,'stderr':r.stderr}
def gitshow(path, commit=CAND):
 r=subprocess.run(['git','-C',str(RUST),'show',f'{commit}:{path}'],text=True,capture_output=True)
 if r.returncode: raise RuntimeError(r.stderr)
 return r.stdout
def blob(path,commit=CAND):
 r=subprocess.run(['git','-C',str(RUST),'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
 return r.stdout.strip() if r.returncode==0 else None
def oracle_blob(path):
 r=subprocess.run(['git','-C',str(ORACLE),'rev-parse',f'HEAD:{path}'],text=True,capture_output=True)
 return r.stdout.strip() if r.returncode==0 else None
def excerpt_rust(out,path,ranges):
 lines=gitshow(path).splitlines()
 chunks=[]
 for a,b in ranges:
  chunks.append(f'-- {path}:{a}-{b} at {CAND}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
 (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')
def excerpt_oracle(out,path,ranges):
 lines=(ORACLE/path).read_text().splitlines()
 chunks=[]
 for a,b in ranges:
  chunks.append(f'-- {path}:{a}-{b} at oracle HEAD\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
 (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')

paths=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs','rust/crates/client/ui-permission-presets/src/units/u147b/vector.rs','rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','rust/crates/client/ui-core/src/chat/locale_data.rs','rust/crates/client/ui-core/src/locale/generated.rs','rust/crates/client/ui-settings-general/src/units/u158a/locales.rs','rust/crates/client/ui-theme/src/units/u138a/locales.rs','rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs','rust/crates/client/ui-action-cards/src/units/u142a/copy.rs','rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs','rust/crates/client/ui-conversation/src/units/u117a/locales.rs','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/runtime_boot.rs']
rows=[]
for p in paths:
 old=blob(p,F45); new=blob(p,CAND)
 rows.append({'path':p,'fleet45_blob':old,'candidate_blob':new,'unchanged_since_fleet45':old==new and old is not None})
(ART/'static/relevant-file-blob-equality.json').write_text(json.dumps({'generated_at':utc(),'fleet45':F45,'candidate':CAND,'rows':rows},indent=1))

# Oracle/copy input identity proof. The oracle checkout is the same clean commit used by fleet45;
# every scoped Rust localization source below is byte-identical, so the fleet45 parse-compare inputs are exactly unchanged.
oracle_files=['packages/client/ui-settings-general/src/client/locales.ts','packages/client/ui-chat/src/client/locale.ts','packages/client/ui-theme/src/client/locales.ts','packages/client/ui-shortcuts/src/client/locales.ts','packages/client/ui-action-cards/src/client/locales.ts','packages/client/ui-settings-session-log/src/client/locales.ts','packages/client/ui-permission-presets/src/client/locales.ts','packages/client/ui-conversation/src/client/locales.ts']
rust_copy_files=['rust/crates/client/ui-settings-general/src/units/u158a/locales.rs','rust/crates/client/ui-core/src/chat/locale_data.rs','rust/crates/client/ui-theme/src/units/u138a/locales.rs','rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs','rust/crates/client/ui-action-cards/src/units/u142a/copy.rs','rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs','rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','rust/crates/client/ui-conversation/src/units/u117a/locales.rs']
status=run(['git','diff','--name-only','--']+oracle_files,cwd=ORACLE)
head=run(['git','rev-parse','HEAD'],cwd=ORACLE)['stdout'].strip()
copy_rows=[]
for rp in rust_copy_files:
 copy_rows.append({'rust_path':rp,'fleet45_blob':blob(rp,F45),'candidate_blob':blob(rp,CAND),'unchanged_since_fleet45':blob(rp,F45)==blob(rp,CAND)})
proof={'generated_at':utc(),'method':'transitive exact-input proof, not copied conclusions: fleet45 mechanically compared these inputs as zero-diff; candidate Rust copy blobs are byte-identical and oracle checkout is the same clean commit','oracle_head':head,'oracle_relevant_dirty_files':[x for x in status['stdout'].splitlines() if x], 'oracle_blobs':{p:oracle_blob(p) for p in oracle_files},'rust_copy_inputs':copy_rows,'fleet45_zero_diff_artifacts':['fleet45-central028-94dca89/settings-chat-effects-popovers/locale-diff.json','chat-settings-diff.json','theme-diff.json','shortcuts-diff.json','actioncards-diff.json','sessionlog-diff.json','permission-diff.json','enterbehavior-diff.json'],'copy_status':'pass' if head=='4b399c39a6d1479cd84ca591b4d7c88e24d38a96' and not status['stdout'].strip() and all(r['unchanged_since_fleet45'] for r in copy_rows) else 'recheck-required'}
(ART/'copy-input-proof.json').write_text(json.dumps(proof,indent=1))

# Exact line-bearing excerpts.
excerpt_rust('rust-main-settings-chat-effects.txt','rust/apps/dsh-gpui/src/main.rs',[(5824,5868),(6567,6602),(6715,6742),(7440,7564),(7605,7654),(7791,7825),(12787,12812),(13337,13405),(18113,18152),(18319,18391),(19123,19196),(19885,19950)])
excerpt_rust('rust-transcript-production.txt','rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(1869,1926)])
excerpt_rust('rust-markdown-adapter.txt','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(416,466)])
excerpt_rust('rust-primitive-markdown.txt','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',[(509,583),(849,883)])
excerpt_rust('rust-transcript-preference-row.txt','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',[(88,99),(230,238),(291,318)])
excerpt_rust('rust-enter-behavior-row.txt','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',[(63,84)])
excerpt_rust('rust-permission-view.txt','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',[(359,432),(528,580),(593,799)])
excerpt_rust('rust-permission-vector.txt','rust/crates/client/ui-permission-presets/src/units/u147b/vector.rs',[(1,40)])
excerpt_oracle('oracle-presentation-policy.txt','packages/client/ui-chat/src/client/presentation-policy.ts',[(1,110)])
excerpt_oracle('oracle-transcript-view.txt','packages/client/ui-chat/src/client/transcript-view.ts',[(1,90)])
excerpt_oracle('oracle-chat-apply.txt','packages/client/ui-chat/src/client/apply.ts',[(155,225),(292,310)])
excerpt_oracle('oracle-theme-presenter.txt','packages/client/ui-layout/src/client/theme-presenter.ts',[(75,100)])
excerpt_oracle('oracle-gradient-markdown.txt','packages/client/ui-theme/src/styles/gradient-shadow-text.css',[(57,64),(90,104),(174,182)])
excerpt_oracle('oracle-permission-index.txt','packages/client/ui-permission-presets/src/client/index.ts',[(180,205)])
excerpt_oracle('oracle-modal-layer.txt','packages/client/ui-primitives/src/useModalLayer.ts',[(49,115)])
excerpt_oracle('oracle-permission-row.txt','packages/client/ui-permission-presets/src/client/PermissionRow.tsx',[(55,75)])
excerpt_oracle('oracle-permission-css.txt','packages/client/ui-permission-presets/src/client/PermissionSelect.module.css',[(75,96)])
excerpt_oracle('oracle-submission-policy.txt','packages/client/ui-conversation/src/client/input/submission-policy.ts',[(45,90)])
excerpt_oracle('oracle-config-form.txt','packages/client/ui-settings/src/client/config-form.ts',[(120,140)])

# Grep proofs at exact commit.
greps=[]
for pattern in ['popupSelect','command\\.decorate','markdown_document\\(text, None','compact: false','split\\(\',\'\\)']:
 r=run(['git','grep','-n','-E',pattern,CAND,'--','rust/apps/dsh-gpui','rust/crates/client/ui-permission-presets','rust/crates/client/ui-chat','rust/crates/client/ui-conversation'],cwd=RUST)
 greps.append({'pattern':pattern,'returncode':r['returncode'],'matches':r['stdout'].splitlines()[:160], 'command':r['cmd']})
(ART/'logs/static-grep.json').write_text(json.dumps({'generated_at':utc(),'greps':greps},indent=1))
(ART/'logs/static-grep.txt').write_text('\n'.join('## '+g['pattern']+'\n'+('\n'.join(g['matches']) if g['matches'] else '(no matches)') for g in greps)+'\n')

# Diffstat scoped since fleet45.
diff=run(['git','diff','--stat',F45,CAND,'--','rust/apps/dsh-gpui','rust/crates/client/ui-chat','rust/crates/client/ui-primitives','rust/crates/client/ui-permission-presets','rust/crates/client/ui-conversation'],cwd=RUST)
(ART/'static/fleet45-to-candidate-scope-diff.txt').write_text('$ '+diff['cmd']+'\n'+diff['stdout']+diff['stderr'])

# Row-order exact static scan by line anchors.
main=gitshow('rust/apps/dsh-gpui/src/main.rs').splitlines()
def find_line(needle,start=18060):
 for i in range(start,len(main)):
  if needle in main[i]: return i+1
 return None
anchors={
 'permission':find_line('col = col.child(self.permission_picker.clone())'),
 'language':find_line('settings-language-selector'),
 'appearance':find_line('self.appearance_row.clone()'),
 'font':find_line('self.font_settings_group.clone()'),
 'transcript':find_line('self.transcript_settings.clone()'),
 'developerTools':find_line('settings-developer-tools'),
 'shortcut':find_line('shortcut_ui::settings_row'),
 'linkOpening':find_line('settings-link-opening'),
 'enterBehavior':find_line('col = col.child(self.enter_behavior_row.clone())'),
 'performanceUsage':find_line('settings-performance-usage'),
 'actionCards':find_line('settings-action-cards'),
 'sessionLog':find_line('settings-session-log-upload'),
 'desktopChannel':find_line('render_desktop_channel_row'),
 'currentVersion':find_line('render_current_version_row'),
}
ordered=list(anchors)
lines=[anchors[k] or 10**9 for k in ordered]
row={'generated_at':utc(),'method':'exact-candidate static inspection via git show '+CAND+':rust/apps/dsh-gpui/src/main.rs; no checkout mutation','candidate_order':ordered,'line_anchors':anchors,'monotonic_order':all(a<b for a,b in zip(lines,lines[1:])),'oracle_expected':'permission -20, language 0, appearance 10, font-size 11, transcript-view 12, developer-tools 15, shortcuts 16, link-opening 17, composer-enter 20, performance-usage 30, action-cards 40, session-log-deepseek 90, desktop-update-channel 95, current-version 100','status':'pass' if all(a<b for a,b in zip(lines,lines[1:])) else 'fail'}
(ART/'row-order.json').write_text(json.dumps(row,indent=1))
print(json.dumps({'status':'ok','copy_status':proof['copy_status'],'row_order':row['status'],'unchanged_scoped_files':sum(1 for r in rows if r['unchanged_since_fleet45']),'total':len(rows)}))
