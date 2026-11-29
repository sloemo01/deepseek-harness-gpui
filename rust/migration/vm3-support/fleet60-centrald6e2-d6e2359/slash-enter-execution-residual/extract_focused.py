#!/usr/bin/env python3
"""Extract exact line-numbered focused candidate/oracle evidence. Read-only; uses git show only."""
import subprocess,pathlib
rust='/Users/devin/repos/deepseek-harness-gpui'; ts='/Users/devin/repos/deepseek-harness'
commit='d6e23593aa48c69ef4e823a842eaddb61d2ad200'; oracle='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
outdir=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/slash-enter-execution-residual')
rust_specs=[
('rust/apps/dsh-gpui/src/main.rs',5071,5128,'typed slash admission / fallthrough'),
('rust/apps/dsh-gpui/src/main.rs',12113,12152,'catalog lazy loading failure cache no retry'),
('rust/apps/dsh-gpui/src/main.rs',12208,12229,'detached execution clear draft only Err handled'),
('rust/apps/dsh-gpui/src/main.rs',12231,12298,'menu key handling and pick'),
('rust/apps/dsh-gpui/src/main.rs',13626,13638,'toggle detection plain guard'),
('rust/apps/dsh-gpui/src/main.rs',18941,18988,'render detection plain guard and raw slash trigger state'),
('rust/apps/dsh-gpui/src/main.rs',19102,19163,'command claim facts raw menu open enter claimed'),
('rust/apps/dsh-gpui/src/main.rs',19188,19245,'menu overlay hiding'),
('rust/crates/ui-prelude/src/composer_view.rs',86,118,'composer Enter resolution'),
('rust/crates/ui-prelude/src/composer_view.rs',209,218,'consume prevent default stop propagation'),
('rust/crates/client/ui-core/src/composer/draft_state.rs',333,350,'enter action consume overlay'),
('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',542,553,'enter claimed cell wired into composer input'),
('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',617,622,'inputbar rerender updates enter claimed'),
('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',753,765,'parent menu key listener'),
('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',472,515,'trigger guard behavior'),
('rust/crates/api/session-controller/src/units/u003/session.rs',652,670,'session command empty attachments maps false'),
('rust/apps/dsh-gpui/src/remote.rs',377,391,'null filtered to none'),
('rust/crates/api/session-controller/src/units/u003/remote.rs',170,193,'optional command admission contract'),
('rust/crates/interaction/commands/src/units/u007c/runtime.rs',756,771,'Ok(None) admission misses'),
('rust/apps/web/src/backend.rs',2952,2998,'backend execute slash command agent'),
('rust/apps/web/src/backend.rs',5828,5860,'commands execute route'),
('rust/apps/dsh/src/desktop.rs',197,223,'desktop profile command runtime extraction'),
('rust/apps/dsh/src/desktop_remote.rs',845,855,'desktop remote command runtime injection'),
('rust/crates/boot/app-boot/src/units/u093a/factories.rs',1208,1244,'profile command runtime provision'),
]
oracle_specs=[
('packages/client/ui-commands/src/client/service.ts',321,367,'oracle slash adjudication strong wait and canonical input command'),
('packages/client/ui-commands/src/client/service.ts',397,435,'oracle execute admission miss error'),
('packages/client/ui-commands/src/client/service.ts',460,478,'oracle detached error notice'),
('packages/client/ui-commands/src/client/directory.ts',136,147,'oracle directory ensureReady failure'),
('packages/client/ui-conversation/src/client/input/machine.ts',138,153,'oracle slash enters adjudication and busy enter ignored'),
('packages/client/ui-conversation/src/client/input/machine.ts',178,203,'oracle adjudication/submission failure notices and claim restore'),
('packages/client/ui-conversation/src/client/input/facade.ts',96,103,'oracle claimed guard mapping'),
('packages/client/ui-conversation/src/client/input/facade.ts',245,260,'oracle guard passed to trigger tracking'),
('packages/client/ui-input-trigger/src/client/controller.ts',265,311,'oracle menu Enter arbitration'),
('packages/client/ui-input-trigger/src/core/menu.ts',77,128,'oracle empty menu auto close'),
('packages/client/ui-conversation/src/client/input/editor/keymap.ts',330,340,'oracle menu arbitration before submit'),
]
def show(repo,c,path): return subprocess.check_output(['git','-C',repo,'show',f'{c}:{path}'],text=True).splitlines()
def write(path,repo,c,specs,title):
 with path.open('w') as f:
  f.write(f'# exact {title} {c} focused excerpts (git show; line-numbered)\n\n')
  for p,a,b,label in specs:
   text=show(repo,c,p)
   f.write(f'## {label}: {p}:{a}-{b}\n')
   for i in range(a,min(b,len(text))+1): f.write(f'{i}: {text[i-1]}\n')
   f.write('\n')
write(outdir/'focused-candidate-excerpts.txt',rust,commit,rust_specs,'candidate')
write(outdir/'oracle-excerpts.txt',ts,oracle,oracle_specs,'oracle')
print('wrote focused-candidate-excerpts.txt and oracle-excerpts.txt')
