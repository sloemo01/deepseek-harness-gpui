# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Exact candidate: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation` / centralec5 integration).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Rust source mode: exact `git show 31fa71b4669701467269b310d760e99e69779a77:<path>` blobs only; the mutable parent checkout HEAD was not used as candidate source. Numbered excerpts are in `excerpts/`; exact extraction commands are in `logs/commands.log`.

## Freshness, runtime serialization, and constraints

- Runtime manifest: `/Users/devin/dsh-fleet46-runtime/build-manifest.json`, candidate commit exact-match `true`, built at `2026-11-29T06:28:47.371348+00:00` (`build-manifest-copy.json`, `logs/binary-verification.log`).
- Verified at `2026-11-29T06:39:24Z`: `dsh-gpui` sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, matching manifest; mtime `Nov 28 22:28:47 2026`; size `58968816`. `dsh` sha256 likewise matched.
- No product source edited; no commit/push/PR/branch switch; no cargo build, dependency install, extra worktree, binary copy, node_modules copy, payload-cache copy, or target-dir copy. Artifact content is screenshots/logs/JSON/small source excerpts/scripts only.
- Runtime interaction evidence: a fresh `runtime_validate.py` driver was prepared for the verified binary and the mandatory `/tmp/dsh46-runtime-lock`. At evidence-write time the lock was continuously owned by other fleet lanes (`sync-session-multiclient-residual`, `memory-payload-node-attribution`, then `right-sidebar-start-cards-residual`); no lane process was launched by this validator before lock acquisition. Because static exact-candidate evidence is conclusive for the three defects, runtime non-completion is treated as inconclusive rather than as a pass or product regression. See `runtime-results.json` for final serialized-lock status after the driver is stopped.

## Oracle contract evidence

Focused oracle commands (full output: `logs/oracle-focused-tests.log`):

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose
```

Results at `2026-11-29T06:37:15Z`-`06:37:27Z`: input matrix **16/16 passed**; paste-filtered input-bar selection **8 passed, 142 skipped by filter**. These pin ordinary-send read-only/clear behavior, busy Enter lock, failure/drift preservation, mixed paste behavior, paste insertion, and one-paste undo boundary.

Key oracle facts (numbered excerpts in `excerpts/`):

- `packages/client/ui-conversation/src/client/input/machine.ts:6-9`: claimed commands and ordinary messages occupy one frozen in-flight slot; the message stays read-only until Host acceptance.
- `machine.ts:205-216`: accepted default-sink submission emits `commit-draft` with `retainSuffixOf: null`; failure emits no commit.
- `facade.ts:801-814`: commit clears committed content and cuts undo history.
- `InputBar.tsx:162-171` and `ComposerContentEditable.tsx:34-42`: machine-busy phases derive `editable=false` and bind `contentEditable=false`.
- `view-binding.ts:135-167`: paste and editing commands are refused while `machineBusy` or locked.
- `runtime.ts:41-47,246-267`: external pasted text strips U+E100..U+E11D and U+FFFC, inserts over the selection, and forms its own undo boundary.

## Fleet45 overlap at exact candidate

`fleet45-to-candidate-relevant-diff.txt` mechanically shows:

- `composer_view.rs`, `input_bar.rs`, `draft_state.rs`, `input_facade.rs`, and `u121b/runtime.rs` are unchanged from fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` to exact candidate `31fa71b4669701467269b310d760e99e69779a77`.
- Only `rust/apps/dsh-gpui/src/main.rs` changed among lane-critical files, and a `git diff -G` for the lane-relevant patterns (`composer_submitting`, `composer_draft_text`, `commands/execute`, `submitted_draft`, `SessionInputShell`, `commit_draft`) is empty.

Therefore wave26/central ec5e99a5 changes did not alter the lane-critical submission/draft/paste logic. The three fleet45 defects are **residual**, not stale and not fixed. No new lane defect was identified by this static comparison.

## Defects

### composer-submit-draft-paste-D1 — in-flight composer draft remains mutable instead of immutable/read-only (high, residual)

Oracle refs: `machine.ts:6-9`; `InputBar.tsx:162-171`; `ComposerContentEditable.tsx:34-42`; `view-binding.ts:135-167`; `input-matrix.client.spec.tsx:316-330`.  
Candidate refs: `input_bar.rs:163-170,617-631,1016-1024`; `composer_view.rs:138-205,231-318,424-445`; `main.rs:12485-12613,13553-13685,19083-19089`.

`InputBar` derives `editable = live && !locked && !machine_busy` at exact candidate line 170, but the editor constructor passes that boolean only to `ComposerInput.set_can_submit` at line 626. Inside `ComposerInput`, `can_submit` is read only for Enter submission at line 189. Newline insertion, deletion, undo/redo, cut, paste, platform text replacement, and IME marking all mutate the draft with no editable/read-only/machine-busy gate (`static-analysis.json`). The mouse-down focus path refuses focus when non-editable, but an already-focused editor remains live through submission. Additionally, argued command execution in `main.rs:12485-12613` never enters a busy phase while `commands/execute` is pending.

Reproduction: start a submission and, before Host acceptance, type, paste, delete, undo, cut, or use IME. For a slower reproduction, submit an argued input command and edit while `commands/execute` is pending. The oracle rejects those mutations; the candidate applies them.

### composer-submit-draft-paste-D2 — accepted submission fails to clear committed content after any in-flight drift (high, residual)

Oracle refs: `machine.ts:190-216`; `facade.ts:801-814`; `input-matrix.client.spec.tsx:159-170`.  
Candidate refs: `main.rs:12589-12600` and `main.rs:13670-13680`; correct but unintegrated facade `input_facade.rs:607-615,1552-1562`.

The candidate clears ordinary submissions only when the current composer text is byte-identical to the original submission (`this.composer_draft_text(cx) == draft_text` at exact candidate line 13673); command success uses the analogous trim equality at line 12592. If D1 drifts the draft, acceptance leaves the already-sent prefix plus drift in the composer. The oracle emits commit-draft on acceptance and clears committed content/history. The correct migrated `SessionInputShell.commit_draft` exists in `input_facade.rs:1552-1562`, but exact-candidate grep shows no `SessionInputShell` reference in `main.rs`; it is not the live integrated path.

Reproduction: submit `hello`, append ` world` before acceptance (possible because D1), then observe acceptance. Oracle clears committed content; candidate leaves `hello world` because it differs from `hello`.

### composer-submit-draft-paste-D3 — integrated paste path does not strip reference placeholder codepoints (medium, residual)

Oracle refs: `runtime.ts:41-47,246-267`; `facade.ts:451-459`.  
Candidate refs: `composer_view.rs:294-315`; `draft_state.rs:173-178`; contrast unintegrated `u121b/runtime.rs:14-27,597-604`.

The live paste branch reads `item.text()` and calls `Draft.insert`; `Draft.insert` only normalizes CRLF/CR to LF. It does not strip U+FFFC or U+E100..U+E11D. The sanitizer exists in the rich-editor u121b implementation, but the integrated GPUI `ComposerInput` path bypasses that model.

Reproduction: paste `A<U+FFFC><U+E100>B`. Oracle inserts `AB`; candidate leaves the invisible/missing-glyph codepoints in the visible/submittable draft.

## Pass/fail matrix

Machine-readable matrix: `analysis-matrix.json`. Summary:

| row | status |
| --- | --- |
| in-flight ordinary draft immutable/read-only | **fail-static** |
| in-flight command draft immutable/read-only | **fail-static** |
| paste refused while machine busy/in-flight | **fail-static** |
| accepted ordinary submission clears committed content after drift | **fail-static** |
| accepted command submission clears committed content after drift | **fail-static** |
| failed/refused ordinary submission preserves draft | pass-static |
| failed/refused command submission preserves draft | pass-static |
| local echo registered before Host prompt | pass-static |
| one ordinary in-flight submission and Enter lock | pass-static |
| successful exact-match clear cuts undo history | pass-static (narrow; contingent on D2) |
| paste inserts plain text over selection | pass-static |
| paste normalizes CRLF/CR to LF | pass-static |
| paste is one undo boundary | pass-static |
| mixed image+text paste preserves text | pass-static |
| paste strips reference placeholders | **fail-static** |

## Artifact guide

- `analysis-matrix.json` — machine-readable pass/fail matrix and defect register.
- `static-analysis.json` — exact-candidate pattern/line checks and exact file hashes.
- `fleet45-overlap.json`, `fleet45-to-candidate-relevant-diff.txt` — fixed/stale/residual classification and mechanical stale-check evidence.
- `excerpts/` — numbered exact candidate, oracle source, and focused oracle-test excerpts.
- `logs/commands.log`, `logs/commits.txt`, `logs/oracle-focused-tests.log`, `logs/binary-verification.log`.
- `runtime_validate.py`, `macgui.py`, `runtime-results.json`, `logs/runtime-*`, `screenshots/` — runtime evidence if the serialized lock was acquired; otherwise the blocked/inconclusive serialization record.

Report generated `2026-11-29T06:41:41.953575Z`.
