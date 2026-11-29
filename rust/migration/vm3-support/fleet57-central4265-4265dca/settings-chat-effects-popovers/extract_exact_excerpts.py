#!/usr/bin/env python3
"""Extract line-bearing immutable exact-candidate/oracle excerpts for this lane."""
import subprocess,pathlib,json,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/settings-chat-effects-popovers')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND='4265dcaee0524760e053106a80a1dab890e3831f'
OCOMMIT='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def show(repo,commit,path):
 r=subprocess.run(['git','-C',str(repo),'show',f'{commit}:{path}'],text=True,capture_output=True)
 if r.returncode: raise RuntimeError(r.stderr)
 return r.stdout.splitlines()
def extract(repo,commit,out,path,ranges):
 lines=show(repo,commit,path); chunks=[]
 for a,b in ranges:
  chunks.append(f'-- {path}:{a}-{b} at {commit}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
 (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')
def rust(out,path,ranges): extract(RUST,CAND,out,path,ranges)
def oracle(out,path,ranges): extract(ORACLE,OCOMMIT,out,path,ranges)
(ART/'excerpts').mkdir(exist_ok=True)
rust('rust-main-scoped-current.txt','rust/apps/dsh-gpui/src/main.rs',[(100,116),(5852,5895),(5914,5935),(6745,6755),(6915,6930),(7548,7583),(7657,7705),(7843,7875),(7895,7945),(12134,12154),(15405,15416),(17148,17175),(17863,18235),(18910,18922),(19228,19246),(19770,19810),(20020,20125),(20166,20196)])
rust('rust-transcript-current.txt','rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(1960,2035)])
rust('rust-markdown-current.txt','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(40,58),(228,275),(365,378)])
rust('rust-primitive-markdown-current.txt','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',[(680,690),(735,745),(1035,1045)])
rust('rust-transcript-row-current.txt','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',[(150,318)])
rust('rust-enter-row-current.txt','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',[(90,195)])
rust('rust-permission-view-current.txt','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',[(160,293),(396,492),(593,835)])
rust('rust-permission-vector.txt','rust/crates/client/ui-permission-presets/src/units/u147b/vector.rs',[(1,40)])
rust('rust-theme-font-rows-current.txt','rust/crates/client/ui-theme/src/units/u138a/rows.rs',[(250,342)])
rust('rust-question-reply-copy-current.txt','rust/crates/client/ui-user-questions/src/units/u123b/view.rs',[(1000,1115)])
oracle('oracle-presentation-policy.txt','packages/client/ui-chat/src/client/presentation-policy.ts',[(1,110)])
oracle('oracle-transcript-view.txt','packages/client/ui-chat/src/client/transcript-view.ts',[(1,90)])
oracle('oracle-chat-apply.txt','packages/client/ui-chat/src/client/apply.ts',[(155,225),(292,310)])
oracle('oracle-theme-presenter.txt','packages/client/ui-layout/src/client/theme-presenter.ts',[(75,100)])
oracle('oracle-gradient-markdown.txt','packages/client/ui-theme/src/styles/gradient-shadow-text.css',[(57,64),(90,104),(163,182)])
oracle('oracle-permission-index.txt','packages/client/ui-permission-presets/src/client/index.ts',[(1,8),(160,205)])
oracle('oracle-modal-layer.txt','packages/client/ui-primitives/src/useModalLayer.ts',[(49,115)])
oracle('oracle-permission-row-current.txt','packages/client/ui-permission-presets/src/client/PermissionRow.tsx',[(55,75)])
oracle('oracle-permission-css.txt','packages/client/ui-permission-presets/src/client/PermissionSelect.module.css',[(75,96)])
oracle('oracle-submission-policy.txt','packages/client/ui-conversation/src/client/input/submission-policy.ts',[(45,90)])
oracle('oracle-config-form.txt','packages/client/ui-settings/src/client/config-form.ts',[(120,145)])
oracle('oracle-settings-slot-order-current.txt','packages/client/ui-permission-presets/src/client/index.ts',[(169,173)])
# append additional slot-order sources to the same file for one compact reference
extra=[]
for path,ranges in [
 ('packages/client/locale/src/client/index.ts',[(622,626)]),
 ('packages/client/ui-theme/src/client/index.ts',[(630,643)]),
 ('packages/client/ui-settings-general/src/client/index.ts',[(80,120)]),
 ('packages/client/ui-chat/src/client/apply.ts',[(174,225)]),
 ('packages/client/ui-conversation/src/client/apply.ts',[(190,200)]),
 ('packages/client/ui-shortcuts/src/client/index.ts',[(38,46)]),
 ('packages/client/ui-action-cards/src/client/mount.ts',[(55,64)]),
 ('packages/client/ui-settings-session-log/src/client/index.ts',[(32,40)]),
]:
 lines=show(ORACLE,OCOMMIT,path)
 for a,b in ranges:
  extra.append(f'-- {path}:{a}-{b} at {OCOMMIT}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
p=ART/'excerpts'/'oracle-settings-slot-order-current.txt'
p.write_text(p.read_text()+'\n\n'+'\n\n'.join(extra)+'\n')
oracle('oracle-preference-row-current.txt','packages/client/ui-chat/src/client/settings/PreferenceRow.tsx',[(1,59)])
oracle('oracle-link-row-current.txt','packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx',[(30,47)])
oracle('oracle-performance-row-current.txt','packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx',[(31,47)])
oracle('oracle-font-family-row-current.txt','packages/client/ui-theme/src/client/FontFamilyRow.tsx',[(1,66)])
oracle('oracle-question-reply-current.txt','packages/client/ui-user-questions/src/client/QuestionReplyView.tsx',[(26,62)])
oracle('oracle-use-clipboard-copy-current.txt','packages/client/ui-primitives/src/use-clipboard-copy.ts',[(18,44)])
print(json.dumps({'status':'ok','generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'candidate':CAND,'oracle':OCOMMIT}))
