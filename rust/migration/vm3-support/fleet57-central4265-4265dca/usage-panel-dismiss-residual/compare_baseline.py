#!/usr/bin/env python3
"""Compare exact fleet56/fleet57 relevant source objects for usage-panel dismissal."""
import subprocess,hashlib,json,pathlib
from datetime import datetime,timezone
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
A='71192adb8480ad4c6102f808a241edc620829e61'; B='4265dcaee0524760e053106a80a1dab890e3831f'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/usage-panel-dismiss-residual')
files={
 'usage.rs':'rust/crates/client/ui-chat/src/units/u116b/usage.rs',
 'turn_tail.rs':'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs',
 'controls.rs':'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
 'format.rs':'rust/crates/client/ui-core/src/chat/format.rs',
 'u115a-view.rs':'rust/crates/client/ui-chat/src/units/u115a/view.rs',
 'main.rs':'rust/apps/dsh-gpui/src/main.rs',
}
def show(c,p): return subprocess.run(['git','-C',str(R),'show',f'{c}:{p}'],capture_output=True,text=True,check=True).stdout
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(s): return s.splitlines()
def line_no(ls,needle):
 for i,l in enumerate(ls,1):
  if needle in l:return i
def extract_fn(ls,fn_name,indent='    '):
 start=line_no(ls,fn_name)
 if start is None:return ''
 end=len(ls)
 for i in range(start+1,len(ls)+1):
  if ls[i-1].startswith(indent+'fn ') and i!=start:
   end=i-1;break
 return '\n'.join(ls[start-1:end])
def scoped_main(src):
 ls=lines(src); out={}
 for n in ['fn escape_key_down','fn close_drawer_surface','fn close_stats_popover_on_escape']:
  out[n.split()[-1]]=extract_fn(ls,n)
 st=line_no(ls,'let usage_toggle = {')
 if st:
  end=min(len(ls),st+24)
  for i in range(st,min(len(ls),st+35)+1):
   end=i
   if 'as dsh_client_ui_chat::units::u116b::controls::RowCallback' in ls[i-1]:break
  out['usage_toggle']='\n'.join(ls[st-1:end])
 key=line_no(ls,'.on_key_down(cx.listener(Self::escape_key_down))')
 if key: out['root_key_mouse_wiring']='\n'.join(ls[key-1:min(len(ls),key+25)])
 det=line_no(ls,'let detailed_usage = self')
 if det: out['detailed_mode_projection']='\n'.join(ls[det-1:min(len(ls),det+7)])
 return out
rows=[]
for label,path in files.items():
 a=show(A,path); b=show(B,path)
 rows.append({'label':label,'path':path,'fleet56_sha256':sha(a),'candidate_sha256':sha(b),'whole_file_equal':a==b})
blocks=[]
a_main=show(A,files['main.rs']); b_main=show(B,files['main.rs'])
am=scoped_main(a_main); bm=scoped_main(b_main)
for k in sorted(set(am)|set(bm)):
 a=am.get(k,'');b=bm.get(k,'')
 blocks.append({'block':k,'fleet56_sha256':sha(a),'candidate_sha256':sha(b),'fleet56_bytes':len(a.encode()),'candidate_bytes':len(b.encode()),'exact_equal':a==b})
obj={'compared_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'fleet56_commit':A,'candidate_commit':B,'files':rows,'main_blocks':blocks,'overall_relevant_diff_empty':all(r['whole_file_equal'] for r in rows),'note':'All comparisons use immutable git objects at exact commits. Empty relevant diff means post-fleet56 candidate changes do not touch usage panel content/timing/click/dismissal implementation.'}
(ART/'diff-71192-relevant.json').write_text(json.dumps(obj,indent=2,sort_keys=True)+'\n')
text=[f'fleet56 {A} -> candidate {B} relevant-path comparison\n']
for r in rows:text.append(f"{r['path']}: whole_file_equal={r['whole_file_equal']} fleet56={r['fleet56_sha256']} candidate={r['candidate_sha256']}\n")
for r in blocks:text.append(f"main block {r['block']}: exact_equal={r['exact_equal']} fleet56={r['fleet56_sha256']} candidate={r['candidate_sha256']}\n")
diff=subprocess.run(['git','-C',str(R),'diff','--stat',A,B,'--']+list(files.values()),capture_output=True,text=True).stdout
text.append('\ngit diff --stat for exact relevant paths:\n'+(diff or '(empty)\n'))
(ART/'diff-71192-relevant.txt').write_text(''.join(text))
print(json.dumps({'files_equal':all(r['whole_file_equal'] for r in rows)},indent=2))
