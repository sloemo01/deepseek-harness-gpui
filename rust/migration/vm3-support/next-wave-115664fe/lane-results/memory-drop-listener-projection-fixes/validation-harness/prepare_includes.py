#!/usr/bin/env python3
"""Prepare behavior-exact include copies for rustc's include! inner-doc limitation.

Only leading module-doc comment markers are rewritten from //! to //. All items,
statements, tests, and whitespace after the marker are byte-identical.
"""
from pathlib import Path

root = Path('/Users/devin/dsh7-lane-memory-drop-listener-projection-fixes')
out = Path(__file__).parent / 'generated'
out.mkdir(exist_ok=True)
for relative in [
    'rust/crates/api/session-controller/src/units/u002/control.rs',
    'rust/crates/api/session-controller/src/units/u002/listeners.rs',
    'rust/crates/api/session-controller/src/units/u003/projections.rs',
]:
    source = (root / relative).read_text()
    sanitized = '\n'.join(
        '//' + line[3:] if line.startswith('//!') else line
        for line in source.split('\n')
    )
    (out / Path(relative).name).write_text(sanitized)
