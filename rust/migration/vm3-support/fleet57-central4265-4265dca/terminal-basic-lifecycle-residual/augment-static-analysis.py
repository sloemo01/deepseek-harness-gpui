#!/usr/bin/env python3
"""Populate the exact-candidate defect catalogue after mechanical oracle/Rust comparison."""
import json, datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/terminal-basic-lifecycle-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/terminal-basic-lifecycle-residual/result.json')
static=json.loads((ART/'static-analysis.json').read_text())
base=json.loads(BASE.read_text())
verification=('fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, '
 'rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical '
 'to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). '
 'The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate '
 '4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.')
defects=[]
runtime_correlated={'T53-1','T45-1','T45-2'}
for d in base['defects']:
    x=dict(d)
    x['fleet56_status']='residual baseline evidence, not current proof'
    x['fleet57_status']='residual'
    x['status']='static-exact+runtime-correlated' if x['id'] in runtime_correlated else 'static-exact'
    x['fleet57_verification']=verification
    defects.append(x)
static['defects']=defects
static['defect_count']=len(defects)
static['runtime_implementation_evidence']='backend.rs exact candidate lines 2323 and 2597-2599 construct Arc<TerminalController<LocalTerminalRuntime>>; lines 3542-3690 route terminal RPCs through it. Runtime wire observations are therefore Rust implementation evidence, not oracle JS behavior.'
static['augmented_at']=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
(ART/'static-analysis.json').write_text(json.dumps(static,indent=2))
print(json.dumps({'defect_count':len(defects),'ids':[x['id'] for x in defects]},indent=2))
