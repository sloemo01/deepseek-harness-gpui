#!/usr/bin/env python3
"""Populate the exact-candidate defect catalogue after mechanical oracle/Rust comparison."""
import json, datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/terminal-basic-lifecycle-residual/result.json')
static=json.loads((ART/'static-analysis.json').read_text())
base=json.loads(BASE.read_text())
verification=(
 'fleet58 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/terminal.rs, '
 'ui-sidebar-terminal locales, gateway stream_server.rs, and webhost remote_mux.rs is byte-identical to immediate fleet57 baseline '
 '4265dcaee0524760e053106a80a1dab890e3831f. rust/apps/dsh-gpui/src/main.rs and rust/apps/web/src/backend.rs changed for other fleet58 surfaces, '
 'but all six integrated terminal lifecycle/input/roster functions, the complete integrated terminal render block, and all nine backend terminal RPC functions are byte-identical after line shifts '
 '(terminal-file-stability.json, additional-file-stability.json, gpui-terminal-function-stability.json, gpui-terminal-render-block-stability.json, backend-terminal-function-stability.json). '
 'The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate '
 '725e33f29b3c3e336fa9aade145c7de68d95701b; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.')
replacements={
 'rust/apps/web/src/backend.rs:3681-3690':'rust/apps/web/src/backend.rs:3725-3739',
 'rust/apps/dsh-gpui/src/main.rs:15884-15900':'rust/apps/dsh-gpui/src/main.rs:16021-16038',
 'open_terminal at 13588-13637':'open_terminal at 13642-13691',
 'main.rs:16001-16011':'main.rs:16138-16152',
 'rust/apps/dsh-gpui/src/main.rs:14131-14185':'rust/apps/dsh-gpui/src/main.rs:14282-14313',
 'rust/apps/dsh-gpui/src/main.rs:14052-14098':'rust/apps/dsh-gpui/src/main.rs:14180-14227',
 'rust/apps/dsh-gpui/src/main.rs:15902-15996':'rust/apps/dsh-gpui/src/main.rs:16042-16137',
 '15960-15969':'16100-16109',
 'main.rs:15920-15985':'main.rs:16057-16129',
}
defects=[]
runtime_correlated={'T53-1','T45-1','T45-2'}
for d in base['defects']:
    x=dict(d)
    # Preserve prior fleet evidence as historical context only; current proof is regenerated here.
    x['prior_fleet57_status']=x.pop('fleet57_status','residual')
    x['prior_fleet57_verification']=x.pop('fleet57_verification',None)
    if 'fleet57_runtime_correlation' in x:
        x['prior_fleet57_runtime_correlation']=x.pop('fleet57_runtime_correlation')
    x.pop('fleet56_status',None); x.pop('fleet56_verification',None)
    for a,b in replacements.items():
        x['rust']=x.get('rust','').replace(a,b)
    x['fleet58_status']='residual'
    x['classification']='residual'
    x['status']='static-exact+runtime-correlated' if x['id'] in runtime_correlated else 'static-exact'
    x['fleet58_verification']=verification
    defects.append(x)
static['defects']=defects
static['defect_count']=len(defects)
static['runtime_implementation_evidence']='backend.rs exact candidate lines 2326 and 2599-2602 construct/own TerminalController<LocalTerminalRuntime>; lines 3586-3740 route terminal RPCs through it. All nine backend terminal RPC functions are byte-identical to fleet57 after line shifts. Runtime wire observations are therefore Rust implementation evidence, not oracle JS behavior.'
static['augmented_at']=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
(ART/'static-analysis.json').write_text(json.dumps(static,indent=2))
print(json.dumps({'defect_count':len(defects),'ids':[x['id'] for x in defects]},indent=2))
