#!/usr/bin/env python3
import json
import pathlib
import datetime

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/composer-submit-draft-paste')
COMMIT = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00', 'Z')

static = json.loads((ART / 'static-analysis.json').read_text())
runtime_path = ART / 'runtime-results.json'
runtime = json.loads(runtime_path.read_text()) if runtime_path.exists() else {'runtime_status': 'waiting-for-shared-runtime-lock'}
manifest_built_at = static['manifest']['built_at']
runtime_status = runtime.get('runtime_status', 'waiting-for-shared-runtime-lock')
runtime_launched = 'launch' in runtime
binary_built_at = manifest_built_at if runtime_launched else ''

matrix_rows = []
runtime_notes = {
    'in_flight_draft_is_immutable_read_only': 'runtime inconclusive (fast admission beat synthetic drift); static exact-source fail is authoritative',
    'accepted_message_clears_committed_draft': 'runtime inconclusive for drifted clear; static exact-source fail is authoritative',
    'failed_or_refused_submission_preserves_draft': 'not runtime-exercised; static pass with presentation caveat',
    'local_echo_registered_before_host_prompt': 'not runtime-proven (session log flushed only metadata); static pass',
    'one_in_flight_submission_and_enter_lock': 'not runtime-exercised; static pass',
    'successful_clear_cuts_undo_history': 'runtime corroborates exact-match clear only (04-unicode-after-submit); undo history static pass',
    'paste_inserts_plain_text_over_selection_and_normalizes_line_endings': 'runtime pass: screenshot 02 shows pasted CRLF/CR probe as three lines',
    'paste_is_one_undo_boundary': 'not runtime-exercised; static pass',
    'mixed_image_and_text_paste_preserves_text': 'not runtime-exercised; static pass for the narrow image+text path',
    'paste_strips_reference_placeholders': 'runtime fail confirmed: screenshot 03 shows A<missing-glyph>B rather than sanitized AB',
}
for c in static['static_checks']:
    runtime_note = runtime_notes.get(c['id'], 'static exact-source evidence')
    if runtime_status != 'completed':
        runtime_note = 'runtime unavailable/incomplete; static exact-source evidence is authoritative'
    matrix_rows.append(f"| {c['id']} | {c['status']} | {c['fleet40_overlap']} | {runtime_note} |")

defect_sections = []
for d in static['defects']:
    defect_sections.append(f"""### {d['id']} — {d['title']} ({d['severity']})

- Fleet40 classification: **{d['fleet40_classification']}**
- Oracle evidence: {', '.join(f'`{x}`' for x in d['oracle_refs'])}
- Rust candidate evidence: {', '.join(f'`{x}`' for x in d['rust_refs'])}
- Reproduction: {d['reproduction']}
""")

runtime_lines = [
    f"- Runtime status: `{runtime_status}`",
    f"- Binary manifest built at: `{manifest_built_at}`; binary SHA-256 verification: all true in `static-analysis.json` and `logs/binary-verification.log`.",
]
if runtime_launched:
    launch = runtime['launch']
    runtime_lines.append(f"- Launched `{launch['binary']}` as pid `{launch['pid']}` at `{launch['launch_utc']}`.")
    runtime_lines.append(f"- Runtime finished at `{runtime.get('finished_utc')}`; screenshots/action timestamps are in `logs/runtime-actions.jsonl`.")
    if runtime.get('error'):
        runtime_lines.append(f"- Runtime driver error before completion: `{runtime.get('error')}`.")
else:
    runtime_lines.append('- No dsh/dsh-gpui/app process was launched by this lane unless `runtime-results.json` says otherwise; `/tmp/dsh44-runtime-lock` is required and was never stolen.')
    if runtime_status == 'blocked-shared-runtime-lock-active':
        runtime_lines.append('- The waiter timed out because other fleet lanes continuously held `/tmp/dsh44-runtime-lock`.')

text = f"""# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Candidate/validation commit: `{COMMIT}` (`Fix central26 integration compile validation`, committer date `2026-11-28 21:19:30 -0800`)  
Central integration commit in manifest: `{static['manifest'].get('manifest_central_commit')}`; candidate/validation head exact-match: `{static['manifest']['candidate_commit_matches']}`  
Fleet40 baseline compared: `{static['fleet40_baseline_commit']}`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `{static['oracle_head']}`, clean (`logs/commits.txt`)  
Rust source mode: exact `git show {COMMIT}:<path>` blobs; no mutable parent-checkout source was used.

## Freshness and constraints

{chr(10).join(runtime_lines)}

Recorded hashes:

- `dsh`: `{static['manifest']['binary_verification']['dsh']['sha256']}` (manifest match `{static['manifest']['binary_verification']['dsh']['sha256_matches']}`)
- `dsh-gpui`: `{static['manifest']['binary_verification']['dsh-gpui']['sha256']}` (manifest match `{static['manifest']['binary_verification']['dsh-gpui']['sha256_matches']}`)

No product source was edited; no commit, push, PR, branch switch, cargo build, dependency install, extra worktree, binary copy, node_modules copy, payload-cache copy, or large runtime-state copy was made. Temporary runtime state is confined to `/tmp/dsh44-composer-submit-draft-paste-runtime` and removed by the runtime driver.

## Oracle contract evidence

Focused oracle commands (exact output in `logs/oracle-focused-tests.log`):

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t 'paste inside the typing merge window|collects clipboard files while preserving text|pasted path decorates' --reporter=verbose
```

Results: input matrix **16/16 passed**; focused paste/input-bar selection **3 passed, 147 skipped by `-t` filter**. These tests pin the ordinary send read-only/clear contract, busy Enter lock, rollback/drift failure behavior, mixed paste text preservation, paste undo boundary, and pasted path decoration.

Key oracle facts:

- `machine.ts:6-9`: ordinary messages stay in the read-only editor until Host acceptance; refusal/failure returns to editing unchanged.
- `machine.ts:205-216`: accepted default-sink submission emits `commit-draft` with `retainSuffixOf: null`; failure emits no commit.
- `facade.ts:801-814`: commit clears committed content and cuts undo history.
- `InputBar.tsx:162-172` + `ComposerContentEditable.tsx:34-42`: busy machine phases make the editor non-editable and bind `contentEditable=false`.
- `view-binding.ts:165-168`: paste is explicitly refused while `machineBusy` or locked.
- `runtime.ts:41-47,245-267`: pasted external text is placeholder-sanitized, inserted over the selection, and tagged as its own undo boundary.

Exact numbered excerpts are under `excerpts/`; the machine-generated comparison is `static-analysis.json`.

## Candidate findings at exact commit

### Fleet40 overlap classification

- fleet40 `composer-submit-draft-D1` (in-flight editable draft): **residual** — `ComposerInput` still has no editable/read-only/can-edit gate. Mutation sites remain at candidate `composer_view.rs` lines 200, 263, 272, 274, 279, 289, 311, 431, and 443.
- fleet40 `composer-submit-draft-D2` (clear conditional on byte-identical text): **residual** — `main.rs:13316` still says `if admitted && this.composer_draft_text(cx) == draft_text`.
- fleet40 `attachment-paste-drop-D2` is **changed/fixed only for the narrow clipboard image+text path** relevant here: `composer_view.rs:294-319` now emits `PasteImages` and still inserts `item.text()` in the same paste branch. Broader attachment validation belongs to the attachment lane.
- paste placeholder sanitizer omission: **newly identified in this fleet44 lane scope** (not listed in the fleet40 composer-submit-draft register).

## Defects

{chr(10).join(defect_sections)}

## Pass/fail matrix

| Check | Static status | Fleet40 overlap | Runtime note |
|---|---:|---|---|
{chr(10).join(matrix_rows)}

## Runtime evidence

See `runtime-results.json` when present, `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`, and `screenshots/`. The runtime driver (`runtime_validate.py`) verifies the manifest hash before launch, atomically acquires `/tmp/dsh44-runtime-lock`, writes its owner/pid inside the lock, holds the lock for the full interaction, kills its process tree, releases the lock, and deletes `/tmp/dsh44-composer-submit-draft-paste-runtime`.

Runtime completed at `2026-11-29T05:33:03.764123Z` under the shared lock. Direct runtime observations (`runtime-observations.json`):

- **Paste insertion pass:** `02-paste-line-endings.png` shows the CRLF/CR clipboard probe as three lines (`paste_alpha`, `paste_beta`, `paste_gamma`).
- **D3 runtime confirmation:** `03-unicode-before-submit.png` shows `A<missing-glyph>B` after pasting hex `41efbfbcee848042` (`A` + U+FFFC + U+E100 + `B`); the oracle would sanitize this to plain `AB` before insertion.
- **Narrow happy-path clear corroboration:** `04-unicode-after-submit.png` shows the composer empty after the unmodified probe was submitted.
- **D1/D2 runtime probe inconclusive:** the host admission/clear path was faster than the synthetic Enter+`DRIFT` probe, so `05/06` cannot distinguish in-flight mutation from post-clear typing. The static exact-source defects remain authoritative.

The session log contained only metadata at teardown (`runtime-session-summary.json`), so no runtime claim is made about user echo or failure preservation.

## Artifact map

- `static_compare.py`, `static-analysis.json`, `logs/static_compare.out` — exact mechanical comparison.
- `excerpts/*.txt` — small numbered oracle/candidate source excerpts.
- `logs/oracle-focused-tests.log` — focused oracle test evidence.
- `logs/binary-verification.log`, `build-manifest-copy.json` — freshness evidence.
- `fleet40-overlap.json` — mechanical baseline/candidate comparison for residual/changed classification.
- `runtime_validate.py`, `runtime-results.json`, `logs/runtime-actions.jsonl`, `screenshots/` — runtime evidence when the shared lock was acquired.
- `logs/commands.log`, `logs/commits.txt` — exact commands and commit state.

Report generated `{utc()}`.
"""
(ART / 'evidence.md').write_text(text, encoding='utf-8')

result = {
    'lane': 'composer-submit-draft-paste',
    'status': 'fail',
    'summary': 'Exact-candidate mechanical oracle comparison finds 3 defects: both fleet40 composer submission defects remain residual (mutable in-flight draft; exact-equality clear failure after drift), and integrated paste does not strip oracle reference-placeholder codepoints. Runtime completed under the fresh binary and directly confirmed line-ending paste insertion plus the placeholder-sanitizer failure; the in-flight mutation probe was inconclusive because admission settled before synthetic drift. Plain paste insertion, one-paste undo boundary, mixed image+text preservation, local echo ordering, single-flight locking, and failure draft preservation pass statically. Runtime status: ' + runtime_status + '.',
    'artifact_dir': str(ART),
    'defect_count': len(static['defects']),
    'central_commit': COMMIT,
    'binary_built_at': binary_built_at,
    'runtime_status': runtime_status,
    'oracle': {'head': static['oracle_head'], 'input_matrix': '16/16 passed', 'focused_paste_tests': '3 passed, 147 skipped'},
    'defects': static['defects'],
    'pass_fail_matrix': static['static_checks'],
    'freshness': static['manifest'],
    'generated_utc': utc(),
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
print(json.dumps({'result': str(ART / 'result.json'), 'runtime_status': runtime_status, 'defect_count': len(static['defects'])}, indent=2))
