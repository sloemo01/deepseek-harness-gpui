# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration). The merge parents are fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and central `028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d` (`logs/commits.txt`).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Rust source mode: exact `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` blobs only; the mutable parent checkout HEAD was not used as candidate source.

## Freshness, runtime serialization, and constraints

- Runtime manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`, candidate commit exact-match `true`, built at `2026-11-29T06:01:22.763363+00:00` (`build-manifest-copy.json`).
- Verified before launch: `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, matching manifest; mtime `Nov 28 22:01:22 2026`; size `58362464`.
- First verified launch under `/tmp/dsh45-runtime-lock`: pid `2712` at `2026-11-29T06:09:30.100118Z`; process tree killed and lock released at `2026-11-29T06:09:44.365224Z`. That run's composer-focus probe was invalid (macOS consumed the first synthetic click as window activation), so it is not used as product evidence. A corrected double-click driver waited behind the same lock but was terminated while `/tmp/dsh45-runtime-lock` remained owned by other lanes; see `runtime-results.json`. No runtime product regression is claimed.
- No product source edited; no commit/push/PR/branch switch; no cargo build, dependency install, extra worktree, binary copy, node_modules copy, payload-cache copy, or target-dir copy. Runtime state is confined to `/tmp/dsh45-composer-submit-draft-paste-runtime` and removed by the driver; screenshots/logs/JSON/source excerpts only are in this artifact directory.

## Oracle contract evidence

Focused oracle commands (full output: `logs/oracle-focused-tests.log`):

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose
```

Results: input matrix **16/16 passed**; paste-filtered input-bar selection **8 passed, 142 skipped by filter**. These pin ordinary-send read-only/clear behavior, busy Enter lock, failure/drift preservation, mixed paste behavior, paste insertion, and one-paste undo boundary.

Key oracle facts (numbered excerpts in `excerpts/`):

- `packages/client/ui-conversation/src/client/input/machine.ts:6-9`: claimed commands and ordinary messages occupy one frozen in-flight slot; the message stays read-only until Host acceptance.
- `machine.ts:205-216`: accepted default-sink submission emits `commit-draft` with `retainSuffixOf: null`; failure emits no commit.
- `facade.ts:801-814`: commit clears committed content, retains only an explicitly suffix-compatible typed-during-flight suffix where applicable, and clears undo history.
- `InputBar.tsx:162-172` and `ComposerContentEditable.tsx:34-42`: machine-busy phases derive `editable=false` and bind `contentEditable=false`.
- `view-binding.ts:165-168`: paste is refused while `machineBusy` or locked.
- `runtime.ts:41-47,245-267`: external pasted text strips U+E100..U+E11D and U+FFFC, inserts over the selection, and forms its own undo boundary.

## Fleet44 overlap at exact candidate

`logs/fleet44-to-candidate-changed-files.txt` and `logs/fleet44-candidate-main.diff` mechanically show that the lane-critical files `composer_view.rs`, `draft_state.rs`, and `input_bar.rs` are unchanged. `main.rs` gained central028 model-picker integration only in this lane scope; no submission/draft/paste logic changed. Therefore the fleet44 conclusions are not stale: the three defects are residual, with line shifts in `main.rs`.

## Defects

### composer-submit-draft-paste-D1 — in-flight composer draft remains mutable instead of immutable/read-only (high, residual)

Oracle refs: `machine.ts:6-9`; `InputBar.tsx:162-172`; `ComposerContentEditable.tsx:34-42`; `view-binding.ts:165-168`; `input-matrix.client.spec.tsx:315-330`.  
Candidate refs: `input_bar.rs:163-170,623-630`; `composer_view.rs:56,115-116,189,200,263,272,274,279,289,311,431,443`; `main.rs:12332-12416`.

`InputBar` does derive `editable = live && !locked && !machine_busy`, but that boolean is passed only into `ComposerInput.set_can_submit`. Inside `ComposerInput`, `can_submit` is consulted solely for Enter submission at line 189. Newline insertion, deletion, undo/redo, cut, paste, platform text replacement, and IME marking all mutate the draft with no editable/read-only/machine-busy gate (`logs/composer-view-gate-grep.txt`). Additionally, argued command execution in `main.rs:12332-12416` never enters a busy phase while `commands/execute` is pending.

Reproduction: start a submission and, before Host acceptance, type, paste, delete, undo, cut, or use IME. For a slower reproduction, submit an argued input command and edit while `commands/execute` is pending. The oracle rejects those mutations; the candidate applies them.

### composer-submit-draft-paste-D2 — accepted submission fails to clear committed content after any in-flight drift (high, residual)

Oracle refs: `machine.ts:205-216`; `facade.ts:801-814`; `input-matrix.client.spec.tsx:159-170`.  
Candidate refs: `main.rs:13474-13484` and analogous command clear `main.rs:12393-12403`.

The candidate clears only when the current composer text is byte/trim identical to the original submission (`this.composer_draft_text(cx) == draft_text` at candidate line 13477). If D1 drifts the draft, acceptance leaves the already-sent prefix plus drift in the composer. The oracle emits commit-draft on acceptance and clears committed content/history. The correct migrated `SessionInputShell.commit_draft` exists in `u119b/input_facade.rs:1552-1566`, but exact-candidate grep shows no `SessionInputShell` reference in `main.rs`; it is not the live integrated path.

Reproduction: submit `hello`, append ` world` before acceptance (possible because D1), then observe acceptance. Oracle clears committed content; candidate leaves `hello world` because it differs from `hello`.

### composer-submit-draft-paste-D3 — integrated paste path does not strip reference placeholder codepoints (medium, residual)

Oracle refs: `runtime.ts:41-47,245-267`.  
Candidate refs: `composer_view.rs:294-315`; `draft_state.rs:173-178`; contrast unintegrated `u121b/runtime.rs:22-25,548-605`.

The live paste branch reads `item.text()` and calls `Draft.insert`; `Draft.insert` only normalizes CRLF/CR to LF. It does not strip U+FFFC or U+E100..U+E11D. The sanitizer exists in the rich-editor u121b implementation, but the integrated GPUI `ComposerInput` path bypasses that model.

Reproduction: paste `A￼B`. Oracle inserts `AB`; candidate leaves the invisible/missing-glyph codepoints in the visible/submittable draft.

## Pass/fail matrix

Machine-readable matrix: `analysis-matrix.json`. Summary:

| row | status |
| --- | --- |
| in-flight draft immutable/read-only | **fail** |
| accepted message clears committed draft | **fail** |
| failed/refused submission preserves draft | pass |
| local echo registered before Host prompt | pass |
| one ordinary in-flight submission and Enter lock | pass |
| successful exact-match clear cuts undo history | pass (narrow; contingent on D2) |
| paste inserts plain text over selection, normalizes line endings | pass-static |
| paste is one undo boundary | pass-static |
| mixed image+text paste preserves text | pass-static |
| paste strips reference placeholders | **fail** |

## Artifact guide

- `analysis-matrix.json` — machine-readable pass/fail matrix and defect register.
- `static-analysis.json` — exact-candidate pattern/line checks.
- `fleet44-overlap.json` — fixed/stale/residual classification.
- `excerpts/` — numbered exact candidate and oracle excerpts.
- `logs/commands.log`, `logs/commits.txt`, `logs/oracle-focused-tests.log`, `logs/fleet44-candidate-main.diff`, `logs/composer-view-gate-grep.txt`.
- `runtime_validate.py`, `macgui.py`, `runtime-results.json`, `logs/runtime-actions.jsonl`, `screenshots/` — runtime evidence when the serialized lock is acquired.

Report generated `2026-11-29T06:14:36.783575Z`.
