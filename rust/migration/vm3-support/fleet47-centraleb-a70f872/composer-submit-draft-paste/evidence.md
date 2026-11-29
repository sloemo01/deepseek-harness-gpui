# composer-submit-draft-paste validation evidence

Lane: `composer-submit-draft-paste`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation` / centraleb integration).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Rust evidence mode: exact `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>` blobs only. The mutable parent checkout HEAD (`57a22bc1c9747bb065bf72aa8a7435697f503641` when inspected) was not used as candidate source.

## Freshness, serialization, and constraints

- Runtime manifest copied to `build-manifest-copy.json`; candidate commit exact-match `true`, built at `2026-11-29T06:54:46.166035+00:00`.
- `binary-verification.json` records verification at `2026-11-29T07:01:31.975106Z`: `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size `59187744`, matching manifest; `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, matching manifest.
- Runtime status: **completed**. The driver acquired `/tmp/dsh47-runtime-lock` at `2026-11-29T07:02:50.350778Z`, launched verified `dsh-gpui` pid `34593` at `2026-11-29T07:02:50.351097Z`, released the lock at `2026-11-29T07:03:04.774600Z`, killed its process tree, and removed `/tmp/dsh47-composer-submit-draft-paste-runtime`. Backend readiness was observed; process exit after boot was `null` before deliberate teardown. Exact launch/screenshot timestamps are in `runtime-analysis.json` and `runtime-results.json`.
- Runtime positive evidence: `screenshots/02-paste-line-endings.png` shows CRLF/CR clipboard text as three visible lines; `screenshots/03-unicode-before-submit.png` shows a replacement/missing glyph between `A` and `B` after pasting `A` + U+FFFC + U+E100 + `B`; `screenshots/04-unicode-after-submit.png` carries `A<glyph>B` into the session/sidebar title and shows the happy-path exact submission cleared. The Unicode screenshots corroborate D3 at runtime.
- Runtime limitations: the burst in-flight mutation probe was inconclusive (no pre-submit typed-text control screenshot and local admission may settle faster than synthetic drift), and the session file was torn down before user inbox events flushed (`user_texts: []`). No positive runtime mutability claim is made; D1/D2 are exact-source static findings.
- No product source edited; no commit/push/PR/branch switch; no cargo build, broad test suite, dependency install, extra worktree, binary copy, node_modules copy, payload-cache copy, or target-dir copy. Artifact contents are scripts, excerpts, logs, JSON, and screenshots only.

## Oracle contract evidence

Focused oracle commands (full output `oracle-focused-tests.log`):

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose
```

Results: input matrix **16/16 passed**; paste-filtered input-bar selection **8 passed, 142 skipped by filter**. These pin ordinary-send read-only/clear behavior, busy Enter lock, failure/drift preservation, mixed paste behavior, paste insertion, and one-paste undo behavior.

Key oracle facts (numbered excerpts in `excerpts/`):

- `packages/client/ui-conversation/src/client/input/machine.ts:6-9`: claimed commands and ordinary messages occupy one frozen in-flight slot; the message stays read-only until Host acceptance.
- `machine.ts:205-216`: accepted default-sink submission emits `commit-draft` with `retainSuffixOf: null`; failure emits no commit.
- `facade.ts:801-814`: commit clears committed content/history, retaining only an explicitly suffix-compatible typed-during-flight suffix where applicable.
- `skeleton/InputBar.tsx:162-171` and `input/editor/ComposerContentEditable.tsx:34-42`: machine-busy phases derive `editable=false` and bind `contentEditable=false`.
- `input/editor/view-binding.ts:165-168`: paste is refused while `machineBusy` or locked.
- `input/editor/runtime.ts:41-47,245-267`: external pasted text strips U+E100..U+E11D and U+FFFC, inserts over the selection, and forms its own undo boundary.

## Fleet45 overlap revalidation at exact candidate

This lane did not copy fleet45 conclusions. Mechanical comparison evidence:

- `logs/fleet45-to-candidate-relevant-name-status.txt`: among lane-critical files, only `rust/apps/dsh-gpui/src/main.rs` differs between fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` and exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`.
- `logs/relevant-function-equivalence.txt`: the exact bodies of `begin_text_submission`, `submit_composer_prompt`, `execute_claimed_command`, and `submit_composer_admission` are byte-identical across those commits. The complete files `composer_view.rs`, `draft_state.rs`, `input_bar.rs`, `input_facade.rs`, `input_machine.rs`, and the `u003` Session submission API files are also byte-identical. `u002/composer.rs` changed only in turn-error terminal accounting, not in composer draft, submission-admission, or paste mechanics.
- `logs/fleet45-to-candidate-main-relevant-hunks.diff` contains no lane-critical hunks. The post-fleet45 wave26/visual-parity integration therefore did not repair or otherwise alter this lane's submission/draft/paste mechanics.

Conclusion: fleet45 D1/D2/D3 are **residual**, not fixed and not merely stale. No new lane-scope static regression was found.

## Defects

### composer-submit-draft-paste-D1 — in-flight composer draft remains mutable instead of immutable/read-only (high, residual)

Oracle refs: `machine.ts:6-9`; `InputBar.tsx:162-171`; `ComposerContentEditable.tsx:34-42`; `view-binding.ts:165-168`; input-matrix read-only tests.  
Candidate refs: `input_bar.rs:163-170,617-627,704-709`; `composer_view.rs:189,200,263,272-279,289,294-315,431,443`; `main.rs:12559-12694,13639-13698,19165-19170`.

`derive_input_bar` computes `editable = live && !locked && !machine_busy` at `input_bar.rs:170`, and `InputBar.update` publishes that boolean to `can_submit` at `input_bar.rs:704-709`. In `ComposerInput`, however, that gate is consulted only for Enter submission at `composer_view.rs:189`. Newline insertion, deletion, undo/redo, cut, paste, platform text replacement, and IME marking mutate the draft with no editable/read-only/machine-busy gate (`composer_view.rs:200,263,272-279,289,311,431,443`). Paste is additionally not refused while busy (`composer_view.rs:294-315`). Argued command execution in `main.rs:12559-12694` never enters a busy phase while `commands/execute` is pending; `InputPhase::Claimed` is not part of `machine_busy` (`input_bar.rs:163-166`, `main.rs:19165-19170`).

Reproduction: start a submission and, before Host acceptance, type, paste, delete, undo, cut, or use IME. For a slower reproduction, submit an argued input command and edit while `commands/execute` is pending. The oracle rejects those mutations; the candidate applies them.

### composer-submit-draft-paste-D2 — accepted submission fails to clear committed content after any in-flight drift (high, residual)

Oracle refs: `machine.ts:205-216`; `facade.ts:801-814`.  
Candidate refs: ordinary submission `main.rs:13750-13766`; command submission `main.rs:12669-12680`.

The ordinary candidate path clears only when the current composer text is byte-identical to the original submission (`this.composer_draft_text(cx) == draft_text` at `main.rs:13753`). The command path similarly requires `trim() == submitted_draft` (`main.rs:12672`). If D1 drifts the draft, acceptance leaves the already-sent prefix plus drift in the composer. The oracle emits commit-draft on acceptance and clears committed content/history. The migrated `SessionInputShell.commit_draft` exists in `u119b/input_facade.rs:1552-1566`, but exact-candidate grep shows no `SessionInputShell` reference in `main.rs`; it is not the live integrated path.

Reproduction: submit `hello`, append ` world` before acceptance (possible because D1), then observe acceptance. Oracle clears committed content; candidate leaves `hello world` because it differs from `hello`.

### composer-submit-draft-paste-D3 — integrated paste path does not strip reference placeholder codepoints (medium, residual)

Oracle refs: `runtime.ts:41-47,252-266`.  
Candidate refs: `composer_view.rs:294-315`; `draft_state.rs:173-178`.

The live paste branch reads `item.text()` and calls `Draft.insert`; `Draft.insert` only normalizes CRLF/CR to LF. It does not strip U+FFFC or U+E100..U+E11D. `static-analysis.json` records `integrated_placeholder_regex_present: false` for the integrated path.

Reproduction: paste `A￼B` (`A` + U+FFFC + U+E100 + `B`). Oracle inserts `AB`; candidate leaves the invisible/missing-glyph codepoints in the visible/submittable draft.

## Pass/fail matrix

Machine-readable matrix: `analysis-matrix.json`. Summary:

| row | status |
| --- | --- |
| in-flight draft immutable/read-only | **fail** |
| paste refused while machine busy | **fail** |
| claimed command frozen in-flight slot | **fail** |
| accepted ordinary message clears committed draft | **fail** |
| accepted command clears committed draft | **fail** |
| failed/refused submission preserves draft | pass-static |
| one ordinary in-flight submission and Enter lock | pass-static |
| local echo registered before Host prompt | pass-static |
| paste inserts plain text over selection | pass-static |
| paste normalizes CRLF/CR | pass-runtime-visual+static |
| mixed image+text paste preserves text | pass-static |
| paste is one undo boundary | pass-static-narrow |
| successful exact-match clear cuts undo history | pass-runtime-visual-narrow+static; contingent on D2 |
| paste strips reference placeholders | **fail-runtime-visual+static** |

## Artifact guide

- `analysis-matrix.json` — machine-readable pass/fail matrix and defect register.
- `static-analysis.json` — exact-candidate pattern/line checks.
- `binary-verification.json`, `build-manifest-copy.json` — runtime freshness evidence.
- `excerpts/` — numbered exact candidate and oracle excerpts.
- `logs/relevant-function-equivalence.txt` — byte-equality proof for lane-critical functions/files across fleet45→fleet47 candidates.
- `oracle-focused-tests.log` — focused oracle test output.
- `runtime_validate.py`, `macgui.py`, `runtime-results.json`, `logs/runtime-actions.jsonl`, `screenshots/` — runtime evidence when/if the serialized lock is acquired.

Report generated at candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`; runtime evidence completed `2026-11-29T07:03:04.776401Z`, analysis updated `2026-11-29T07:04:39Z`.
