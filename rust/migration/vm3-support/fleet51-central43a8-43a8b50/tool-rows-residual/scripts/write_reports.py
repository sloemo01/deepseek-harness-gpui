#!/usr/bin/env python3
import json
import pathlib
import datetime

A = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/tool-rows-residual')
m = json.loads((A / 'pass-fail-matrix.json').read_text())
bv = json.loads((A / 'logs/binary-verification.json').read_text())
now = datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00', 'Z')

lines = [
    '# fleet51 tool-rows-residual validation evidence',
    '',
    '## Scope and verdict',
    '- Lane: `tool-rows-residual`',
    '- Exact candidate validated: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`',
    '- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`',
    '- Verdict: **fail**. Thirteen mechanically evidenced oracle-parity defects are present at the exact candidate. No fleet45 defect revalidated as fixed; four additional regressions appeared in `u127a` assembly/rendering since fleet45.',
    '- Validation mode: artifact-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, or extra worktrees.',
    '',
    '## Freshness and runtime serialization',
    '- Shared build manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`',
    f"- Manifest candidate match: `{bv['candidate_commit_matches']}`; manifest built at `{bv['manifest']['built_at']}`.",
    f"- `dsh-gpui` binary: `{bv['files']['dsh-gpui']['path']}`; sha256 `{bv['files']['dsh-gpui']['sha256']}`; size `{bv['files']['dsh-gpui']['size']}`; sha/size matched manifest: `{bv['files']['dsh-gpui']['sha256_matches']}` / `{bv['files']['dsh-gpui']['size_matches']}`.",
    f"- Binary verification time: `{bv['verified_at']}`. Binary filesystem mtime observed: `{bv['files']['dsh-gpui']['mtime']}`; manifest recorded mtime: `{bv['manifest']['files']['dsh-gpui']['mtime']}`.",
    '- Runtime launch time: none. Screenshot time: none.',
    '- Lock discipline: the lane attempted `mkdir /tmp/dsh51-runtime-lock` from about `2026-11-29T09:31:37Z` through `2026-11-29T09:38:27Z`; the lock was continuously owned by other fleet lanes (see `logs/runtime-actions.jsonl`). The lane never stole it, never launched a dsh/dsh-gpui process, terminated only its own waiters, and removed `/tmp/dsh51-tool-rows-runtime`.',
    '- Runtime impact: none on verdicts. Every fail/pass decision below is a direct exact-commit mechanical comparison against the oracle and does not depend on runtime row hydration.',
    '',
    '## Fleet45 comparison',
    '- Fleet45 candidate: `94dca89161d346718661593dcac0d0b06be36273`.',
    '- Relevant files are not byte-identical at 43a8; see `static/relevant-file-hash-comparison.json` and `static/fleet45-to-fleet51-relevant-diff-summary.txt`.',
    '- `u127a/assembly.rs` shrank from 8041 to 4629 bytes and dropped the prior single-file suppression, terminal failure promotion, auto-review handling, and ask row assembly; `u127a/render.rs` dropped running text shimmer. Evidence: `static/fleet45-to-fleet51-tool-row-diff-excerpt.txt`.',
    '- `main.rs`/`transcript.rs` changed process filtering: candidate now has manual bash-only grouping and always-open filtering for failed/stopped turns, but still does not use the oracle process-group projection/render pipeline.',
    '',
    '## Defect matrix',
]

for d in m['defects']:
    lines.extend([
        f"### {d['id']} — {d['severity']} — {d['fleet45_overlap']}",
        f"- Surface: {d['surface']}",
        f"- Result: {d['status']}",
        f"- Finding: {d['summary']}",
        f"- Oracle authority: `{d['oracle_reference']}`",
        f"- Candidate reference: `{d['rust_reference']}`",
        f"- Reproduction/comparison: {d['reproduction']}",
        '- Evidence: ' + ', '.join(f'`{e}`' for e in d['evidence']),
        '',
    ])

lines.append('## Passes / partial passes')
for p in m['passes']:
    lines.extend([
        f"### {p['surface']} — {p['result']}",
        f"- {p['summary']}",
        f"- Oracle authority: `{p['oracle_reference']}`",
        f"- Candidate reference: `{p['rust_reference']}`",
        '- Evidence: ' + ', '.join(f'`{e}`' for e in p['evidence']),
        '',
    ])

lines.extend([
    '## Artifact discipline',
    '- Artifacts contain only JSON, logs, small source excerpts, scripts, and diff excerpts. No binaries, node_modules, payload caches, target directories, `.tmp` extraction trees, or large runtime state were copied. The lane temp root `/tmp/dsh51-tool-rows-runtime` was removed.',
    '- Machine-readable matrix: `pass-fail-matrix.json`. Static extraction checks: `static/static-checks.json`. Exact principal commands: `commands.txt`.',
    f'- Evidence generated: `{now}`.',
])
(A / 'evidence.md').write_text('\n'.join(lines) + '\n')
print('wrote evidence.md')
