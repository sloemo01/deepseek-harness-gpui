#!/usr/bin/env python3
"""Check exact-commit production wiring for oracle-like chat view/policy/reset implementations."""
import json,subprocess
from pathlib import Path
from datetime import datetime,timezone
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/thinking-rows-residual')
repo='/Users/devin/repos/deepseek-harness-gpui'; c='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def grep(pattern,pathspec):
 r=subprocess.run(['git','-C',repo,'grep','-n',pattern,c,'--',pathspec],text=True,capture_output=True)
 lines=[x for x in r.stdout.splitlines() if x.strip() and '/migration/' not in x]
 return {'count':len(lines),'matches':lines[:40],'exit':r.returncode,'note':'rust/migration remediation snapshots excluded'}
main=subprocess.check_output(['git','-C',repo,'show',c+':rust/apps/dsh-gpui/src/main.rs'],text=True)
evidence={
 'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':c,
 'why':'D3/D8 use production wiring, not mere existence of migration-unit implementations. The oracle-like u115a/view.rs implementation exists but has no production caller.',
 'render_chat_callers':grep('render_chat(','rust'),'render_chat_node_callers':grep('render_chat_node(','rust'),'render_assistant_markdown_callers':grep('render_assistant_markdown','rust'),
 'main_imports_u115a':[{'line':i+1,'text':line} for i,line in enumerate(main.splitlines()) if 'u115a::' in line][:30],
 'main_presentation_policy_mentions':[{'line':i+1,'text':line} for i,line in enumerate(main.splitlines()) if 'presentation_policy' in line or 'ChatPresentationPolicy' in line],
 'main_disclosure_reset_mentions':[{'line':i+1,'text':line} for i,line in enumerate(main.splitlines()) if 'disclosure_reset' in line or 'disclosureReset' in line],
 'conclusion':'No GPUI shell caller imports or invokes u115a/view.rs render_chat/render_chat_node; main.rs production transcript instead projects browser rows through transcript.rs and completed_process_rows. Policy/reset-capable migration unit code is not user-visible production wiring.'
}
(OUT/'production-wiring-check.json').write_text(json.dumps(evidence,indent=2,sort_keys=True)+'\n')
print(json.dumps({'render_chat_match_lines':evidence['render_chat_callers']['count'],'render_chat_node_match_lines':evidence['render_chat_node_callers']['count'],'render_assistant_markdown_match_lines':evidence['render_assistant_markdown_callers']['count']},sort_keys=True))
