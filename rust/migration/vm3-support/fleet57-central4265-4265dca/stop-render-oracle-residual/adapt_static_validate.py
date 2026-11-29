#!/usr/bin/env python3
"""Adapt the fleet56 lane validator to fleet57 by replacing only lane/commit/manifest constants."""
from pathlib import Path
src = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/stop-render-oracle-residual/static_validate.py').read_text()
out = src
replacements = [
    ('fleet56-central7119-71192ad', 'fleet57-central4265-4265dca'),
    ('71192adb8480ad4c6102f808a241edc620829e61', '4265dcaee0524760e053106a80a1dab890e3831f'),
    ('973e20525b92dc7cd03d9f693c4dac30531dc9eb', '71192adb8480ad4c6102f808a241edc620829e61'),
    ('dsh-fleet56-runtime', 'dsh-fleet57-runtime'),
    ('F55', 'F56'),
    ('fleet55', 'fleet56'),
    ('8570,8580', '8632,8642'),
    ('browser_app.rs:8577', 'browser_app.rs:8639'),
    ('since fleet56 candidate', 'since fleet56 candidate'),
]
for old, new in replacements:
    out = out.replace(old, new)
# Fix narrative subject after mechanical fleet55->fleet56 replacement.
out = out.replace('post-fleet56 standalone Web shortcut catalog', 'post-fleet56 standalone Web shortcut catalog')
out = out.replace('still failing at 4265dcaee0524760e053106a80a1dab890e3831f', 'still failing at 4265dcae')
out = out.replace('still absent at 4265dcaee0524760e053106a80a1dab890e3831f', 'still absent at 4265dcae')
Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/stop-render-oracle-residual/static_validate.py').write_text(out)
print('wrote adapted static_validate.py')
