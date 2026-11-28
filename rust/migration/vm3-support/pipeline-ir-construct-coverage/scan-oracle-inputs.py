#!/usr/bin/env python3
"""Count migration input extensions and test/oracle references in lanes.json."""
import json
import re
from collections import Counter
from pathlib import Path

rewrite = Path('/Users/devin/repos/deepseek-harness-gpui')
artifact = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-ir-construct-coverage')
lanes = json.loads((rewrite / 'rust/migration/lanes.json').read_text())['lanes']
files = sorted({f for lane in lanes for pkg in lane.get('packages', []) for f in pkg.get('files', [])})
exts = Counter(Path(f).suffix or '<none>' for f in files)
test_pattern = re.compile(r'(^|/)(tests?|__tests__)/|\.(test|spec)\.tsx?$')
tests = [f for f in files if test_pattern.search(f)]
out = {
    'schema': 'dsh-ts2rust-oracle-input-scan-v1',
    'allUniqueLaneInputFileReferences': len(files),
    'extensionCounts': dict(sorted(exts.items())),
    'testOrSpecReferenceCount': len(tests),
    'testOrSpecReferences': tests,
    'cssReferenceCount': exts.get('.css', 0),
    'typescriptTsxReferenceCount': exts.get('.ts', 0) + exts.get('.tsx', 0),
}
(artifact / 'oracle-input-scan.json').write_text(json.dumps(out, indent=2) + '\n')
print(json.dumps(out, indent=2))
