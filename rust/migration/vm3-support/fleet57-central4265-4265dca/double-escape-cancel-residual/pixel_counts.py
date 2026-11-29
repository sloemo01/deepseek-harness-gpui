#!/usr/bin/env python3
"""Write transcript dark-glyph counts for the captured native screenshots."""
import importlib.util
import json
import pathlib

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/double-escape-cancel-residual')
spec = importlib.util.spec_from_file_location('rr', ART / 'run-runtime.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
counts = {}
for name in ['01-initial.png', '02-live-stream-before-escape.png', '03-after-quick-double-escape.png', '04-after-expiry-generation-probe.png', '05-after-pointer-reset-probe.png', '06-final.png']:
    counts[name] = module.transcript_dark_count(ART / name)
probes = [json.loads(line) for line in (ART / 'runtime-actions.jsonl').read_text().splitlines() if 'streaming_visibility_probe' in line]
out = {
    'method': 'dark glyph pixels in native assistant transcript column region [34%-45%]x[8%-76%]; see run-runtime.py transcript_dark_count',
    'counts': counts,
    'post_submit_visibility_probes': probes,
    'interpretation': 'The initial hero screen contains unrelated centered text and is not the zero baseline. After submission but before visible tokens, attempt 0 in the same transcript region had count 0; attempt 1 before Escape had count 1195 with integer rows visibly streaming. Thus the pre-Escape streaming claim does not rely on the hero-screen count.',
    'visual_observation': '02 shows streamed integers through approximately 31; 03 after quick double-Escape has advanced through approximately 41, so output visibly continued after the quick pair. 03-06 are byte-identical screenshots, but session events remain the decisive cancellation negative.',
}
(ART / 'transcript-pixel-counts.json').write_text(json.dumps(out, indent=2, sort_keys=True) + '\n')
print(json.dumps({'written': 'transcript-pixel-counts.json', 'screenshots': len(counts)}, sort_keys=True))
