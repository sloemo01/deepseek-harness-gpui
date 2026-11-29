#!/usr/bin/env python3
"""Hash final small artifact files after report generation."""
import hashlib
import json
import pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/double-escape-cancel-residual')
hashes = {}
for path in sorted(ART.iterdir()):
    if path.is_file() and path.stat().st_size < 5_000_000 and path.name != 'artifact-hashes.json':
        hashes[path.name] = {'sha256': hashlib.sha256(path.read_bytes()).hexdigest(), 'bytes': path.stat().st_size}
(ART / 'artifact-hashes.json').write_text(json.dumps(hashes, indent=2, sort_keys=True) + '\n')
print(json.dumps({'files': len(hashes)}, sort_keys=True))
