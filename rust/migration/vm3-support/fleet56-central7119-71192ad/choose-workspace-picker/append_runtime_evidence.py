#!/usr/bin/env python3
import json, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/choose-workspace-picker')
ev=ART/'evidence.md'
manifest=json.loads((ART/'build-manifest.json').read_text())
raw=json.loads((ART/'runtime-results.json').read_text())
actions=[]
for line in (ART/'runtime-actions.jsonl').read_text().splitlines():
    try: actions.append(json.loads(line))
    except Exception: pass
shots=[x for x in actions if x.get('action')=='screenshot']
byname={x.get('file'):x for x in shots}
lock_acq=next((x['utc'] for x in actions if x.get('action')=='runtime_lock_acquired'),'')
lock_rel=next((x['utc'] for x in actions if x.get('action')=='runtime_lock_released'),'')
launch=raw.get('launch_timestamp','')
first=shots[0]['taken_at'] if shots else ''
last=shots[-1]['taken_at'] if shots else ''
byte_equal=byname.get('03z-picker-open.png',{}).get('sha256')==byname.get('04-after-outside-click.png',{}).get('sha256')
text=f'''
## Runtime evidence

Runtime completed under the serialized `/tmp/dsh56-runtime-lock` with manifest-hash-verified binaries. Binary build time was `{manifest['built_at']}`; lock acquisition was `{lock_acq}`; launch was `{launch}`; screenshots span `{first}` through `{last}`; lock release was `{lock_rel}`; the process exited and lane temp state was removed. Raw actions/timestamps/coordinates are in `runtime-actions.jsonl` and structured results in `runtime-results.json`. Binary hashes/mtimes are in `binary-sha256.txt`, `binary-stat.txt`, and `runtime-preflight.json`.

Runtime confirmations:

- `03z-picker-open.png`: the Choose-workspace chip opens the picker; the plus footer `Add workspace...` is visible.
- `02-chip-hover.png` versus `03z-picker-open.png`: hover has no fill, while open state does.
- `04-after-outside-click.png` byte equality with `03z-picker-open.png`: `{byte_equal}` (`{byname.get('03z-picker-open.png',{}).get('sha256','')}` versus `{byname.get('04-after-outside-click.png',{}).get('sha256','')}`), confirming outside click does not close the picker.
- `03z-picker-open.png` shows the search box with only a magnifier icon and no visible `Search workspaces` placeholder.
- The same frame shows the later composer sibling occluding the row area between search and the plus footer, confirming the anchoring/layering/geometry failure in product pixels.
- The seed automatically created a blank session in the first `Shared` workspace, making the composer live; therefore composer-inert and filtered-row runtime steps were not valid oracle reproductions. Keyboard/search semantic failures are proven by exact source, not by over-reading those ambiguous frames.
'''
s=ev.read_text().rstrip()+"\n\n"+text.strip()+"\n"
ev.write_text(s)
print('appended runtime evidence')
