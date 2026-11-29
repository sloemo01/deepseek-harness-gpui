#!/usr/bin/env python3
import json, pathlib, subprocess
C='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/tool-rows-residual')
outdir=A/'static'; outdir.mkdir(parents=True,exist_ok=True)

def git_lines(path,a,b):
    text=subprocess.check_output(['git','-C',str(R),'show',f'{C}:{path}'],text=True)
    lines=text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))

def file_lines(root,path,a,b):
    lines=(root/path).read_text().splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))

snips={
'rust-trajectory-integration.txt': git_lines('rust/apps/dsh-gpui/Cargo.toml',76,84)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',9371,9385)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19387,19401)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19554,19561),
'rust-nested-tool-rows.txt': git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',470,496)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1552,1602)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1728,1794),
'oracle-nested-tool-rows.txt': file_lines(O,'packages/client/ui-tool/src/client/tool/ToolCallTree.tsx',70,104)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/ToolCallTree.module.css',1,12)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/models/tool-call-model.ts',385,408),
'rust-generic-tool-row.txt': git_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs',1147,1249)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs',1259,1435),
'oracle-generic-tool-row.txt': file_lines(O,'packages/client/ui-primitives/src/DisclosureRow.tsx',64,118)+'\n'+file_lines(O,'packages/client/ui-primitives/src/DisclosureRow.module.css',35,115)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',309,331)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',459,477)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/components/ToolRow.module.css',148,173),
'rust-tool-assembly.txt': git_lines('rust/crates/client/ui-tool/src/units/u127a/assembly.rs',135,190),
'oracle-generic-card.txt': file_lines(O,'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',47,86),
'rust-tool-icons.txt': git_lines('rust/crates/client/ui-tool/src/units/u127a/row.rs',80,105)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs',64,73),
'oracle-tool-icons.txt': file_lines(O,'packages/client/ui-tool/src/client/tool/models/tool-call-model.ts',46,75)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',17,26),
'rust-expansion-and-turn-control.txt': git_lines('rust/apps/dsh-gpui/src/main.rs',19587,19628)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19865,19908)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',2036,2113),
'oracle-turn-control.txt': file_lines(O,'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx',14,60)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css',1,62)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/chat/use-disclosure.ts',1,35),
'rust-process-group-production-gap.txt': git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',539,543)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',768,775)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19587,19628),
'oracle-process-group-rules.txt': file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/README.md',117,125)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/README.md',153,197)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/README.md',201,236)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts',130,170),
'rust-process-activity.txt': git_lines('rust/crates/client/ui-core/src/chat/process.rs',97,135)+'\n'+git_lines('rust/crates/client/ui-core/src/chat/process.rs',137,200),
}
for name,text in snips.items(): (outdir/name).write_text(text)
meta={
 'candidate_commit':C,
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'candidate_subject':subprocess.check_output(['git','-C',str(R),'log','-1','--format=%H %cI %s',C],text=True).strip(),
 'files':sorted(snips),
}
(outdir/'extract-meta.json').write_text(json.dumps(meta,indent=2)+'\n')
print(json.dumps(meta,indent=2))
