#!/usr/bin/env python3
"""Extract exact line-numbered focused candidate evidence. Read-only; uses git show only."""
import subprocess,pathlib
repo='/Users/devin/repos/deepseek-harness-gpui'; commit='725e33f29b3c3e336fa9aade145c7de68d95701b'
out=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/slash-enter-execution-residual/focused-candidate-excerpts.txt')
specs=[
('rust/apps/dsh-gpui/src/main.rs',5047,5105,'typed slash admission / fallthrough'),
('rust/apps/dsh-gpui/src/main.rs',12093,12132,'catalog lazy loading failure cache no retry'),
('rust/apps/dsh-gpui/src/main.rs',12188,12209,'detached execution clear draft only Err handled'),
('rust/apps/dsh-gpui/src/main.rs',12211,12278,'menu key handling and pick'),
('rust/apps/dsh-gpui/src/main.rs',13606,13615,'toggle detection plain guard'),
('rust/apps/dsh-gpui/src/main.rs',18892,18902,'render detection plain guard'),
('rust/apps/dsh-gpui/src/main.rs',18918,18945,'raw slash/reference trigger state'),
('rust/apps/dsh-gpui/src/main.rs',19103,19117,'facts raw menu open enter claimed'),
('rust/apps/dsh-gpui/src/main.rs',19145,19186,'menu overlay hiding'),
('rust/crates/ui-prelude/src/composer_view.rs',86,118,'composer Enter resolution'),
('rust/crates/ui-prelude/src/composer_view.rs',209,218,'consume prevent default stop propagation'),
('rust/crates/client/ui-core/src/composer/draft_state.rs',333,350,'enter action consume overlay'),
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
with out.open('w') as f:
 f.write(f'# exact candidate {commit} focused excerpts (git show; line-numbered)\n\n')
 for path,a,b,title in specs:
  text=subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True).splitlines()
  f.write(f'## {title}: {path}:{a}-{b}\n')
  for i in range(a,min(b,len(text))+1): f.write(f'{i}: {text[i-1]}\n')
  f.write('\n')
print(out)
