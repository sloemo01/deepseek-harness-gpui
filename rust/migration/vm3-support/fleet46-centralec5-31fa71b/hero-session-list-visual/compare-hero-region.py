#!/usr/bin/env python3
"""Compare the hero integration region between fleet45 and fleet46 exact candidates."""
import subprocess,difflib
R='/Users/devin/repos/deepseek-harness-gpui'
old=subprocess.check_output(['git','-C',R,'show','94dca89161d346718661593dcac0d0b06be36273:rust/apps/dsh-gpui/src/main.rs'],text=True).splitlines()
new=subprocess.check_output(['git','-C',R,'show','31fa71b4669701467269b310d760e99e69779a77:rust/apps/dsh-gpui/src/main.rs'],text=True).splitlines()
def region(lines):
    start=next(i for i,l in enumerate(lines) if 'let (workspace_choices, selected_workspace_id)' in l)
    end=next(i for i,l in enumerate(lines[start:],start) if '.child(self.composer(true' in l)
    return lines[start:end+1],start+1,end+1
a,as_,ae=region(old); b,bs,be=region(new)
print(f'fleet45_region_lines={as_}-{ae} fleet46_region_lines={bs}-{be} identical={a==b}')
if a!=b:
    print('\n'.join(difflib.unified_diff(a,b,fromfile='fleet45',tofile='fleet46',lineterm='')))
