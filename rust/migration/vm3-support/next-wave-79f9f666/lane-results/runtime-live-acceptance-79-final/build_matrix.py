#!/usr/bin/env python3
"""Assemble runtime-acceptance-matrix.json + screenshot-index.json from lane artifacts."""
import json, pathlib, hashlib, subprocess, sys

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-79f9f666/lane-results/runtime-live-acceptance-79-final')

def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    shots = sorted(OUT.glob('*.png'))
    index = {}
    for s in shots:
        index[s.name] = {'sha256': sha(s), 'bytes': s.stat().st_size}
    (OUT/'screenshot-index.json').write_text(json.dumps(index, indent=2, sort_keys=True))
    actions = []
    af = OUT/'actions.jsonl'
    if af.exists():
        actions = [json.loads(l) for l in af.read_text().splitlines() if l.strip()]
    mem = {}
    for label in ('base','after-first-turn','final'):
        f = OUT/f'memory-{label}.json'
        if f.exists():
            d = json.loads(f.read_text())
            mem[label] = {'total_rss_mib': d['total_rss_mib'], 'processes': len(d['processes']),
                          'top': sorted([(p['rss_kib'],p['comm']) for p in d['processes']], reverse=True)[:5]}
    disk = {'samples': []}
    dl = OUT/'disk-usage.log'
    if dl.exists():
        rows = [l.split() for l in dl.read_text().splitlines() if len(l.split())>=3]
        samples = [{'t':int(r[0]),'free_mb':int(r[1]),'target_mb':int(r[2])} for r in rows if r[1].isdigit() and r[2].isdigit()]
        if samples:
            disk = {
              'peak_target_mb': max(s['target_mb'] for s in samples),
              'min_free_mb': min(s['free_mb'] for s in samples),
              'final_free_mb': samples[-1]['free_mb'],
              'sample_count': len(samples),
            }
    matrix = {
      'screenshot_index': index,
      'memory': mem,
      'disk': disk,
      'action_count': len(actions),
    }
    print(json.dumps(matrix)[:400])
    return matrix

if __name__ == '__main__':
    main()
