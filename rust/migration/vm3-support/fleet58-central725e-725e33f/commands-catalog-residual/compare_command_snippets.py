#!/usr/bin/env python3
import json,subprocess,hashlib
from pathlib import Path
R=Path('/Users/devin/repos/deepseek-harness-gpui')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-catalog-residual')
OLD='4265dcaee0524760e053106a80a1dab890e3831f'; NEW='725e33f29b3c3e336fa9aade145c7de68d95701b'
def show(c,p):return subprocess.check_output(['git','-C',str(R),'show',f'{c}:{p}'],text=True)
def find_lines(text,needle):
 return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def window(text,line,before=4,after=5):
 lines=text.splitlines(); a=max(1,line-before); b=min(len(lines),line+after)
 return '\n'.join(lines[a-1:b])
targets=[
 {'id':'desktop extracts profile commands service','path':'rust/apps/dsh/src/desktop.rs','needle':'.get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")','before':6,'after':8},
 {'id':'desktop remote stores and injects commands runtime','path':'rust/apps/dsh/src/desktop_remote.rs','needle':'command_runtime: profile.as_ref().map(|profile| profile.commands.clone()),','before':8,'after':4},
 {'id':'desktop remote derives router routes from dispatcher inventory','path':'rust/apps/dsh/src/desktop_remote.rs','needle':'for endpoint in dispatcher_unary_endpoints','before':5,'after':12},
 {'id':'backend selects injected/profile command runtime','path':'rust/apps/web/src/backend.rs','needle':'command_runtime: options','before':2,'after':5},
 {'id':'backend commands/list endpoint live scoped registry read','path':'rust/apps/web/src/backend.rs','needle':'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]','before':4,'after':17},
 {'id':'backend preset scope generation mapping','path':'rust/apps/web/src/backend.rs','needle':'fn command_preset_scope','before':1,'after':6},
 {'id':'profile commands service and mirror share one runtime','path':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','needle':'ctx.provide("commands", self.runtime.clone())?;','before':4,'after':5},
 {'id':'legacy JS command captures mirror into runtime scope','path':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','needle':'.register(definition, capture.routing_key.map(ScopeKey::preset))','before':8,'after':4},
 {'id':'command runtime sorted scoped effective list','path':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','needle':'descriptors.sort_by(|left, right| left.name.cmp(&right.name));','before':12,'after':3},
 {'id':'worker captures command registration routing key','path':'rust/crates/cordis/src/js_bridge/node_worker.rs','needle':'const routingKey = activation?.commandScope;','before':5,'after':18},
 {'id':'worker activation reads preset routing scope service','path':'rust/crates/cordis/src/js_bridge/node_worker.rs','needle':'commandScope: scope?.services?.agentPresetRoutingScope','before':4,'after':8},
 {'id':'presets create routing key and scoped activation service','path':'rust/crates/boot/app-boot/src/units/u093a/presets.rs','needle':'Value::from(routing_key),','before':8,'after':8},
]
rows=[]
for t in targets:
 texts=[]; lines={}
 for c,label in ((OLD,'fleet57'),(NEW,'candidate')):
  txt=show(c,t['path']); texts.append(txt)
  ls=find_lines(txt,t['needle']); lines[label]=ls
  if not ls: break
 if all(lines.get(k) for k in ('fleet57','candidate')):
  snips={k:window(texts[i],lines[k][0],t['before'],t['after']) for i,k in enumerate(('fleet57','candidate'))}
  eq=snips['fleet57']==snips['candidate']
  row={**{x:lines[x][0] for x in lines},'snippet_sha256':{k:hashlib.sha256(v.encode()).hexdigest() for k,v in snips.items()},'snippet_byte_identical':eq,'fleet57_snippet':snips['fleet57'],'candidate_snippet':snips['candidate']}
 else:
  row={'snippet_byte_identical':False,'error':'needle missing in one revision'}
 row.update({'id':t['id'],'path':t['path'],'needle':t['needle'],'fleet57_lines':lines.get('fleet57'),'candidate_lines':lines.get('candidate')})
 rows.append(row)
(OUT/'fleet57-to-fleet58-command-seam-snippet-comparison.json').write_text(json.dumps({'old_commit':OLD,'candidate_commit':NEW,'rows':rows},indent=2)+'\n')
print(json.dumps({'rows':len(rows),'identical':sum(1 for r in rows if r.get('snippet_byte_identical')),'not_identical':[r['id'] for r in rows if not r.get('snippet_byte_identical')]},indent=2))
