#!/usr/bin/env python3
"""Extract exact candidate line-numbered evidence using git show only."""
import pathlib,subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/right-sidebar-panels-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'; CAND='71192adb8480ad4c6102f808a241edc620829e61'
def show(path): return subprocess.check_output(['git','-C',RUST,'show',f'{CAND}:{path}'],text=True).splitlines()
def write(name,path,ranges):
 ls=show(path); out=[]
 for a,b,label in ranges:
  out.append(f'--- {path}:{a}-{b} {label}\n')
  for i in range(a,min(b,len(ls))+1): out.append(f'{i}: {ls[i-1]}\n')
 (ART/'excerpts'/name).write_text(''.join(out))
MAIN='rust/apps/dsh-gpui/src/main.rs'
write('main-browser-actions.txt',MAIN,[(13890,13953,'open_dock_page/open_browser_page dedupe, guide close only on creation path, BrowserController construction')])
write('main-terminal-render.txt',MAIN,[(15768,16012,'integrated terminal render, read-only banner, screen viewport, bottom error path')])
write('main-guide.txt',MAIN,[(16148,16606,'browser fallback, unknown-kind guide fallthrough, unsafe centering, shell chooser, fixed cards, empty More menu, trailing spacer')])
write('main-keys-layout.txt',MAIN,[(20617,20625,'right panel width solve'),(21210,21231,'shell key bindings'),(21275,21290,'application key binding array')])
write('web-shell-browser-row-scope.txt','rust/crates/client/web/src/browser_app.rs',[(13691,13711,'separate web shell Browser guide row; not GPUI integration')])
write('web-shell-post-fleet56-scope.txt','rust/crates/client/web/src/units/u143c/composition.rs',[(316,330,'BrowserActivationReport shape'),(659,690,'static settings manifest activation only')])
print('accurate excerpts written')
