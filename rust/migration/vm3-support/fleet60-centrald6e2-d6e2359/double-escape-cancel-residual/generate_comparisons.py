#!/usr/bin/env python3
"""Mechanical exact-commit comparisons for fleet60 double-escape-cancel-residual."""
import hashlib
import json
import pathlib
import subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/double-escape-cancel-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
PREV = '725e33f29b3c3e336fa9aade145c7de68d95701b'
CUR = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'

def show(commit, path):
    return subprocess.run(['git', '-C', REPO, 'show', f'{commit}:{path}'], text=True, capture_output=True, check=True).stdout

def fn_block(text, startpat):
    lines = text.splitlines()
    si = next((i for i, line in enumerate(lines) if startpat in line), None)
    if si is None:
        return {'found': False}
    ei = si
    for i in range(si + 1, min(len(lines), si + 120)):
        if lines[i] == '    }':
            ei = i
            break
    body = '\n'.join(lines[si:ei + 1])
    return {'found': True, 'start_line': si + 1, 'end_line': ei + 1, 'sha256': hashlib.sha256(body.encode()).hexdigest(), 'body': body}

def numbered_span(text, needle, before, after):
    lines = text.splitlines()
    hits = [i for i, line in enumerate(lines, 1) if needle in line]
    if not hits:
        return {'found': False}
    n = hits[0]
    a = max(1, n - before)
    b = min(len(lines), n + after)
    body = '\n'.join(lines[a - 1:b])
    return {'found': True, 'line': n, 'span': [a, b], 'sha256': hashlib.sha256(body.encode()).hexdigest(), 'body': body}

comparisons = []
def compare(name, path, extract):
    a = extract(show(PREV, path))
    b = extract(show(CUR, path))
    comparisons.append({
        'name': name,
        'path': path,
        'fleet58': {k: v for k, v in a.items() if k != 'body'},
        'candidate': {k: v for k, v in b.items() if k != 'body'},
        'byte_identical_body': a.get('body') == b.get('body'),
        'candidate_body': b.get('body', ''),
    })

mainp = 'rust/apps/dsh-gpui/src/main.rs'
compare('native Escape key handler exact body', mainp, lambda t: fn_block(t, 'fn escape_key_down('))
compare('native close_drawer_surface exact body', mainp, lambda t: fn_block(t, 'fn close_drawer_surface('))
compare('native stop_composer exact body', mainp, lambda t: fn_block(t, 'fn stop_composer('))
compare('native root key registrations context', mainp, lambda t: numbered_span(t, '.on_key_down(cx.listener(Self::escape_key_down))', 2, 4))
compare('native InputBarFacts toast none context', mainp, lambda t: numbered_span(t, 'toast: None,', 7, 3))
browserp = 'rust/crates/client/web/src/browser_app.rs'
compare('standalone Web double-Escape branch context', browserp, lambda t: numbered_span(t, 'let double_press = now - last_escape.get() <= 700.0;', 13, 14))
compare('standalone Web response.stop catalog row context', browserp, lambda t: numbered_span(t, '("response.stop", "conversation", "input.stop", "Esc Esc")', 5, 5))

files = [
    'rust/crates/client/ui-conversation/src/units/u121c/mod.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/stop.rs',
    'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs',
    'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
    'rust/apps/dsh-gpui/src/shortcuts.rs',
    'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs',
    'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs',
    'rust/crates/client/shortcuts/src/units/u144a/mod.rs',
    'rust/crates/api/session-controller/src/units/u003/session.rs',
]
file_rows = []
for path in files:
    a = show(PREV, path).encode()
    b = show(CUR, path).encode()
    file_rows.append({
        'path': path,
        'fleet58_sha256': hashlib.sha256(a).hexdigest(),
        'candidate_sha256': hashlib.sha256(b).hexdigest(),
        'byte_identical': a == b,
        'candidate_lines': len(b.decode().splitlines()),
    })

out = {
    'previous_commit': PREV,
    'candidate_commit': CUR,
    'method': 'git show exact commits; compare anchored body text bytes and whole-file bytes',
    'relevant_non_main_files': file_rows,
    'hunk_comparisons': comparisons,
}
(ART / 'native-relevant-file-comparison.json').write_text(json.dumps(out, indent=2, sort_keys=True) + '\n')
(ART / 'browser-escape-comparison.json').write_text(json.dumps({
    'previous_commit': PREV,
    'candidate_commit': CUR,
    'comparisons': [c for c in comparisons if c['path'] == browserp],
}, indent=2, sort_keys=True) + '\n')
print(json.dumps({
    'hunks': len(comparisons),
    'nonidentical_hunks': [c['name'] for c in comparisons if not c['byte_identical_body']],
    'nonidentical_files': [r['path'] for r in file_rows if not r['byte_identical']],
}, sort_keys=True))
