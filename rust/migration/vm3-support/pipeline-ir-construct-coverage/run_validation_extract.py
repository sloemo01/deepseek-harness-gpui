#!/usr/bin/env python3
"""Run the unmodified ts2rust pipeline on the representative validation file set."""
import json
import subprocess
from pathlib import Path

artifact = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-ir-construct-coverage')
rewrite = Path('/Users/devin/repos/deepseek-harness-gpui')
oracle = Path('/Users/devin/repos/deepseek-harness')
files = [x['file'] for x in json.loads((artifact / 'validation-files.json').read_text())]
for extra in [
    'packages/shell/tool-bash-persistent/src/index.ts',
    'packages/shell/tool-pwsh-persistent/src/index.ts',
]:
    if extra not in files:
        files.append(extra)
files = sorted(dict.fromkeys(files))
ir = Path('/tmp/ts2rust-validation-ir.json')
out = Path('/tmp/ts2rust-validation-skeleton')
extract_cmd = [
    'node', str(rewrite / 'rust/tools/ts2rust-extract.mjs'),
    '--root', str(oracle), '--out', str(ir), *files,
]
skeleton_cmd = [
    'node', str(rewrite / 'rust/tools/ts2rust-skeleton.mjs'),
    '--ir', str(ir), '--out', str(out),
]
print('EXTRACT_COMMAND=' + json.dumps(extract_cmd))
subprocess.run(extract_cmd, check=True)
print('SKELETON_COMMAND=' + json.dumps(skeleton_cmd))
subprocess.run(skeleton_cmd, check=True)
(artifact / 'validation-command-lines.json').write_text(json.dumps({
    'extract_command': extract_cmd,
    'skeleton_command': skeleton_cmd,
    'file_count': len(files),
    'files': files,
}, indent=2) + '\n')
print(f'validated_files={len(files)}')
