#!/usr/bin/env python3
import json, subprocess
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-e4bc48122c/lane-results/popover-icon-edge-state-inventory')
ORACLE=Path('/Users/devin/repos/deepseek-harness'); WT=Path('/Users/devin/dsh11-lane-popover-icon-edge-state-inventory'); CENTRAL=Path('/Users/devin/repos/deepseek-harness-gpui')
P=OUT/'inventory-matrix.json'; d=json.loads(P.read_text())

def find(base,rel,pattern):
 p=base/rel
 if not p.exists(): return None
 for i,l in enumerate(p.read_text(errors='ignore').splitlines(),1):
  if pattern in l: return {'path':rel,'line':i,'text':l.strip()[:500]}
 return None

def setref(row,key,base,file,pattern):
 row[key]['component_file']=file; row[key]['reference']=find(base,file,pattern); row[key].pop('evidence_note',None)

def gitlines(rev,path,patterns):
 r=subprocess.run(['git','-C',str(CENTRAL),'show',f'{rev}:{path}'],text=True,capture_output=True)
 lines=r.stdout.splitlines() if r.returncode==0 else []
 return [{'path':path,'line':i,'text':lines[i-1].strip()[:500],'revision':rev} for i,l in enumerate(lines,1) if any(p in l for p in patterns)]
# correct reviewed references/statuses
for row in d['matrix']:
 if row['id']=='primitive.menu.surface_motion':
  row['web_status']='behaviorally_divergent'; setref(row,'rust_web',WT,'rust/crates/client/web/src/browser_shell.css','.dsh-menuComposerPermission')
  row['notes'] += ' The base browser stylesheet positions local menus but no 40/80/10/20 ms MenuSurface lifecycle was found.'
 if row['id']=='composer.attachments': row['web_status']='missing'; row['rust_web']['component_file']=None; row['rust_web']['reference']=None
 if row['id']=='files.panel': row['web_status']='missing'; row['rust_web']['component_file']=None; row['rust_web']['reference']=None
 if row['id']=='terminal.sidebar': row['web_status']='missing'; row['rust_web']['component_file']=None; row['rust_web']['reference']=None
 if row['id']=='transcript.approval_question_plan': setref(row,'oracle',ORACLE,'packages/client/ui-user-questions/src/client/PlanReviewPanel.tsx','export function PlanReviewPanel')
 if row['id']=='sidebar.more.keyboard': setref(row,'oracle',ORACLE,'packages/client/ui-primitives/src/Menu.tsx','Escape or Shift+Tab close')
 if row['id']=='settings.trigger': setref(row,'mechanical_conversion',WT,'rust/crates/client/ui-settings-general/src/units/u158a/mod.rs','pub fn render_trigger')
 if row['id']=='settings.language_menu': setref(row,'mechanical_conversion',WT,'rust/crates/client/locale/src/units/u145a/language_row.rs','pub struct LanguageRow')
 if row['id']=='settings.remote_connection': setref(row,'mechanical_conversion',WT,'rust/crates/client/remote-connection/src/units/u134a/ui.rs','pub struct RemoteConnectionSection')
# central overlay now includes cad18 browser plus 2fa usage fixes
cad='cad18ccf13f9ea499cc590e58c4616f0c276786b'; cur='2fa6190e461dc3915836eca600c5b471bfd03e89'
d['rust']['current_inventory_baseline_revision']=cur
d['central_current_overlay']={
 'note':'User-directed current central evidence. The assigned lane branch/worktree remains at e4bc, but inventory routing treats these exact merged scopes as current/validated central rather than missing defects.',
 'revisions':{'browser_stop_cancellation':cad,'oracle_turn_usage_presentation':cur},
 'rows':d['cad18_central_overlay']['rows']+[
  {'id':'central.turn_usage.reasoning_suffix','oracle':find(ORACLE,'packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx','reasoning'),'central':{'path':'rust/crates/client/ui-chat/src/units/u116b/usage.rs','revision':cur,'matching_lines':gitlines(cur,'rust/crates/client/ui-chat/src/units/u116b/usage.rs',['reasoning_suffix'])[:8]},'status':'mechanically_converted','evidence':'2fa separates the output token count from a separately colored reasoning suffix, matching the oracle nested-span presentation instead of coloring/merging the entire value.'},
  {'id':'central.turn_usage.safe_integer_guard','oracle':find(ORACLE,'packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx','Number.MAX_SAFE_INTEGER'),'central':{'path':'rust/crates/client/ui-chat/src/units/u116c/turn_tail.rs','revision':cur,'matching_lines':gitlines(cur,'rust/crates/client/ui-chat/src/units/u116c/turn_tail.rs',['MAX_SAFE_INTEGER','count_u64'])[:8]},'status':'mechanically_converted','evidence':'2fa rejects JavaScript-unsafe token counts instead of gaining precision the TS oracle could not represent.'},
  {'id':'central.turn_tail.usage_presentation_integration','oracle':find(ORACLE,'packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx','usage'),'central':{'path':'rust/crates/client/ui-chat/src/units/u116c/turn_tail.rs','revision':cur,'matching_lines':gitlines(cur,'rust/crates/client/ui-chat/src/units/u116c/turn_tail.rs',['usage'])[:8]},'status':'mechanically_converted','evidence':'The exact turn-tail usage parsing/presentation scope is treated as current/validated central per user direction; residual turn-tail evidence should focus on unrelated interactions and runtime mounting.'},
 ]}
# status counts refresh
counts={}
for row in d['matrix']: counts[row['status']]=counts.get(row['status'],0)+1
d['routing_summary']['status_counts_curated_matrix']=counts
# unresolved refresh
un=[]
for row in d['matrix']:
 if not (row['oracle']['reference'] or {}).get('line'): un.append({'side':'oracle','id':row['id'],'file':row['oracle']['component_file']})
 for key in ['rust_gpui','rust_web','mechanical_conversion']:
  q=row[key]
  if q.get('component_file') and not (q.get('reference') or {}).get('line'): un.append({'side':key,'id':row['id'],'file':q.get('component_file')})
d['validation']['reference_resolution']={'unresolved_count':len(un),'unresolved':un,'note':'Null references are explicit routing evidence where a generated analog could not be established in the assigned base; they are not silently elided.'}
d['validation']['commands_run'].append('python3 update_current_central.py')
P.write_text(json.dumps(d,indent=2,ensure_ascii=False))
# rewrite csv statuses
with (OUT/'matrix-summary.csv').open('w') as f:
 f.write('id,surface,category,status,web_status,conversion_status,oracle_file,oracle_line,rust_file,rust_line\n')
 for r in d['matrix']:
  o=(r['oracle']['reference'] or {}); rr=(r['rust_gpui']['reference'] or {})
  f.write(','.join('"'+str(x).replace('"','""')+'"' for x in [r['id'],r['surface'],r['category'],r['status'],r['web_status'],r['conversion_status'],r['oracle']['component_file'],o.get('line',''),r['rust_gpui']['component_file'] or '',rr.get('line','')])+'\n')
print(json.dumps({'unresolved':un,'counts':counts},indent=2))
