#!/usr/bin/env python3
import re, subprocess, json
R='/Users/devin/repos/deepseek-harness-gpui'
O='/Users/devin/repos/deepseek-harness'
C='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
glyphs=['folder-close','folder-open','pin-fill','pin-outline','archive-outline','unarchive-outline','ellipsis-outline','triangle-right-fill','agent-preset-outline','chevron-down-outline','new-chat-outline','loading-outline']
text=open(O+'/packages/client/ui-primitives/src/icons/artwork.ts').read()
out={}
for glyph in glyphs:
    m=re.search(r"'"+re.escape(glyph)+r"': \{ size: ([0-9]+), svg: strokeWidth => `(.+?)` \}", text)
    if not m:
        out[glyph]={'error':'oracle glyph not found'}; continue
    oracle=m.group(2).replace('${strokeWidth}','1')
    try:
      rust=subprocess.check_output(['git','-C',R,'show',f'{C}:rust/crates/ui-prelude/assets/icons/{glyph}-regular.svg'],text=True).strip()
    except subprocess.CalledProcessError:
      out[glyph]={'error':'rust asset missing'}; continue
    out[glyph]={
      'oracle_default_size':int(m.group(1)),
      'exact_svg_match': rust==oracle,
      'rust_blob': subprocess.check_output(['git','-C',R,'rev-parse',f'{C}:rust/crates/ui-prelude/assets/icons/{glyph}-regular.svg'],text=True).strip(),
      'rust_len':len(rust),'oracle_len':len(oracle),
    }
print(json.dumps(out,indent=2,sort_keys=True))
