#!/usr/bin/env python3
import subprocess,pathlib,json,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/settings-chat-effects-popovers')
RUST='/Users/devin/repos/deepseek-harness-gpui'; ORACLE='/Users/devin/repos/deepseek-harness'
CAND='71192adb8480ad4c6102f808a241edc620829e61'; OC='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def show(repo,commit,path):
 r=subprocess.run(['git','-C',repo,'show',f'{commit}:{path}'],text=True,capture_output=True)
 if r.returncode: raise RuntimeError(r.stderr)
 return r.stdout.splitlines()
def write(name,repo,commit,path,ranges):
 lines=show(repo,commit,path); chunks=[]
 for a,b in ranges:
  chunks.append(f'-- {path}:{a}-{b} at {commit}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
 (ART/'excerpts'/name).write_text('\n\n'.join(chunks)+'\n')
write('rust-main-scoped-current.txt',RUST,CAND,'rust/apps/dsh-gpui/src/main.rs',[(5852,5895),(5914,5942),(6688,6755),(6907,6930),(7540,7583),(7657,7705),(7843,7875),(12134,12154),(17863,18235),(18900,18918),(19770,19810),(20020,20125)])
write('rust-transcript-current.txt',RUST,CAND,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',[(1884,1935),(1937,2031)])
write('rust-markdown-current.txt',RUST,CAND,'rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',[(35,56),(225,272),(360,376)])
write('rust-primitive-markdown-current.txt',RUST,CAND,'rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',[(680,695),(735,748),(1039,1048)])
write('rust-transcript-row-current.txt',RUST,CAND,'rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',[(164,263),(291,318)])
write('rust-enter-row-current.txt',RUST,CAND,'rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',[(94,190)])
write('rust-permission-view-current.txt',RUST,CAND,'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',[(165,228),(231,293),(396,492),(593,833)])
write('rust-theme-font-rows-current.txt',RUST,CAND,'rust/crates/client/ui-theme/src/units/u138a/rows.rs',[(256,339)])
write('rust-question-reply-copy-current.txt',RUST,CAND,'rust/crates/client/ui-user-questions/src/units/u123b/view.rs',[(1008,1112)])
# Oracle exact excerpts for the same oracle commit as fleet55.
write('oracle-preference-row-current.txt',ORACLE,OC,'packages/client/ui-chat/src/client/settings/PreferenceRow.tsx',[(1,59)])
write('oracle-link-row-current.txt',ORACLE,OC,'packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx',[(30,47)])
write('oracle-performance-row-current.txt',ORACLE,OC,'packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx',[(31,47)])
write('oracle-transcript-policy-current.txt',ORACLE,OC,'packages/client/ui-chat/src/client/transcript-view.ts',[(12,80)])
write('oracle-performance-policy-current.txt',ORACLE,OC,'packages/client/ui-chat/src/client/performance-usage.ts',[(1,33)])
write('oracle-font-family-row-current.txt',ORACLE,OC,'packages/client/ui-theme/src/client/FontFamilyRow.tsx',[(1,66)])
write('oracle-question-reply-current.txt',ORACLE,OC,'packages/client/ui-user-questions/src/client/QuestionReplyView.tsx',[(26,62)])
write('oracle-use-clipboard-copy-current.txt',ORACLE,OC,'packages/client/ui-primitives/src/use-clipboard-copy.ts',[(18,44)])
# Exact oracle slot order compact evidence.
slot_specs=[('packages/client/ui-permission-presets/src/client/index.ts',(169,173)),('packages/client/locale/src/client/index.ts',(622,626)),('packages/client/ui-theme/src/client/index.ts',(630,643)),('packages/client/ui-settings-general/src/client/index.ts',(86,116)),('packages/client/ui-chat/src/client/apply.ts',(174,225)),('packages/client/ui-conversation/src/client/apply.ts',(195,199)),('packages/client/ui-shortcuts/src/client/index.ts',(42,44)),('packages/client/ui-action-cards/src/client/mount.ts',(58,61)),('packages/client/ui-settings-session-log/src/client/index.ts',(36,38))]
chunks=[]
for path,(a,b) in slot_specs:
 lines=show(ORACLE,OC,path); chunks.append(f'-- {path}:{a}-{b} at {OC}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
(ART/'excerpts'/'oracle-settings-slot-order-current.txt').write_text('\n\n'.join(chunks)+'\n')
print(json.dumps({'status':'ok','generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())}))
