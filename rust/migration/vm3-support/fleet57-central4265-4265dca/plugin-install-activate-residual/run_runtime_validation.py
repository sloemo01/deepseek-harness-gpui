#!/usr/bin/env python3
"""Generate and execute the fleet57 runtime validation probe.

The probe body is inherited from fleet56's serialized runtime validator, with only
lane-specific constants rewritten. The generated exact script is preserved beside
this wrapper as runtime_validate57.py for auditability.
"""
from pathlib import Path
import runpy

fleet56 = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/plugin-install-activate-residual/runtime_validate.py")
art = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/plugin-install-activate-residual")
source = fleet56.read_text()
replacements = {
    '"71192adb8480ad4c6102f808a241edc620829e61"': '"4265dcaee0524760e053106a80a1dab890e3831f"',
    'fleet56-central7119-71192ad/plugin-install-activate-residual': 'fleet57-central4265-4265dca/plugin-install-activate-residual',
    'dsh-fleet56-runtime/dsh': 'dsh-fleet57-runtime/dsh',
    'dsh-fleet56-runtime/build-manifest.json': 'dsh-fleet57-runtime/build-manifest.json',
    '@fleet56-validation/empty-bundle': '@fleet57-validation/empty-bundle',
    'fleet56 zero-row plugin activation persistence fixture': 'fleet57 zero-row plugin activation persistence fixture',
    'fleet56-install-disabled': 'fleet57-install-disabled',
    'dsh55-plugin-runtime-': 'dsh57-plugin-runtime-',
}
for old, new in replacements.items():
    if old not in source:
        raise SystemExit(f"missing expected replacement source: {old}")
    source = source.replace(old, new)
out = art / "runtime_validate57.py"
out.write_text(source)
runpy.run_path(str(out), run_name="__main__")
