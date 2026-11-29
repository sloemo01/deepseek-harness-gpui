#!/usr/bin/env python3
"""Collect exact-commit static evidence excerpts for slash Enter validation."""
import json
import pathlib
import subprocess
from datetime import datetime, timezone

OUT = pathlib.Path(__file__).resolve().parent
RUST_REPO = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE_REPO = pathlib.Path('/Users/devin/repos/deepseek-harness')
CANDIDATE = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

RUST_RANGES = {
    'rust/apps/dsh-gpui/src/main.rs': [
        (1345, 1398, 'command token resolution'),
        (4840, 4907, 'draft change reset and composer submit slash dispatch'),
        (11965, 12003, 'catalog loading and failure caching'),
        (12060, 12257, 'claim synchronization and claimed input execution'),
        (12259, 12375, 'detached execute and menu key/pick handling'),
        (12877, 12972, 'menu filtering and candidate cache'),
        (13196, 13334, 'ordinary prompt admission'),
        (18629, 18878, 'trigger guard, command open facts, enter claim facts'),
        (18917, 18965, 'command overlay construction'),
    ],
    'rust/crates/ui-prelude/src/composer_view.rs': [
        (115, 127, 'editor arbitration gates'),
        (138, 206, 'menu keys and Enter arbitration'),
        (322, 328, 'propagation decision'),
    ],
    'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs': [
        (617, 664, 'gate wiring'),
        (704, 722, 'fact refresh'),
        (843, 852, 'parent menu key interception'),
    ],
    'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs': [
        (41, 58, 'guard tier contract'),
        (473, 517, 'slash detection under guard'),
    ],
    'rust/crates/api/session-controller/src/units/u003/session.rs': [
        (645, 660, 'session.command boolean admission result'),
    ],
}
ORACLE_RANGES = {
    'packages/client/ui-input-trigger/src/client/controller.ts': [(255, 311, 'keyboard arbitration'), (375, 397, 'enter adjudication')],
    'packages/client/ui-input-trigger/src/core/menu.ts': [(1, 15, 'empty ready groups auto-close contract'), (52, 88, 'highlight and auto-close helpers'), (94, 153, 'menu reduction')],
    'packages/client/ui-conversation/src/client/input/editor/keymap.ts': [(318, 340, 'Enter arbitration before submit')],
    'packages/client/ui-conversation/src/client/input/facade.ts': [(96, 103, 'claimed guard tier'), (245, 260, 'trigger tracking uses machine phase')],
    'packages/client/ui-conversation/src/client/input/machine.ts': [(138, 153, 'Enter claimed/adjudicating split'), (156, 183, 'adjudication outcome/failure'), (185, 203, 'submit settlement retention')],
    'packages/client/ui-commands/src/client/service.ts': [(305, 369, 'matchEnter strong wait and dispatch table'), (390, 435, 'canonical command execute admission semantics'), (460, 478, 'detached admission miss notice')],
    'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx': [(192, 203, 'claimed Enter behavior test')],
    'packages/client/ui-commands/tests/service.client.spec.ts': [(762, 810, 'command service behavior tests')],
}


def lines_at(repo, commit, path):
    data = subprocess.check_output(['git', '-C', str(repo), 'show', f'{commit}:{path}'], text=True)
    return data.splitlines()


def collect(repo, commit, ranges, output):
    chunks = []
    metadata = []
    for path, sections in ranges.items():
        lines = lines_at(repo, commit, path)
        for start, end, label in sections:
            chunks.append(f'--- {path}:{start}-{end} ({label}) ---')
            for number in range(start, min(end, len(lines)) + 1):
                chunks.append(f'{number}: {lines[number - 1]}')
            chunks.append('')
            metadata.append({'path': path, 'start': start, 'end': end, 'label': label})
    output.write_text('\n'.join(chunks) + '\n')
    return metadata


def main():
    (OUT / 'excerpts').mkdir(exist_ok=True)
    (OUT / 'logs').mkdir(exist_ok=True)
    meta = {
        'collected_at': datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z'),
        'candidate_commit': CANDIDATE,
        'oracle_commit': ORACLE,
        'rust': collect(RUST_REPO, CANDIDATE, RUST_RANGES, OUT / 'excerpts/rust-candidate-2675a9d.txt'),
        'oracle': collect(ORACLE_REPO, ORACLE, ORACLE_RANGES, OUT / 'excerpts/oracle-typescript-4b399c39.txt'),
    }
    (OUT / 'logs/static-excerpt-index.json').write_text(json.dumps(meta, indent=2, sort_keys=True) + '\n')
    print(json.dumps({'written': True, 'sections': len(meta['rust']) + len(meta['oracle'])}))


if __name__ == '__main__':
    main()
