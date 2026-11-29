# composer-submit-draft validation evidence

Lane: `composer-submit-draft`  
Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`, committer date `2026-11-28T19:33:28-08:00`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean `master`  
Rust source: exact `git show` blobs from the central commit, not the stale parent checkout (`57a22bc1c9747bb065bf72aa8a7435697f503641`)

## Freshness

- Build manifest: `/Users/devin/dsh-fleet40-runtime/build-manifest.json`, copied to `build-manifest-copy.json`.
- Manifest central commit: exact match.
- `binary_built_at`: `2026-11-29T03:47:29Z`.
- Verification log: `binary-verification.log`; both SHA-256 values matched the manifest at `2026-11-29T03:48:05Z`.
- `dsh`: manifest SHA `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0`.
- `dsh-gpui`: manifest SHA `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`.
- Manifest polling: `manifest-poll.log` (once per minute; absent until the builder wrote it at `2026-11-29T03:47:59Z`).

## Oracle contract and mechanical oracle evidence

Focused oracle test run:

```sh
cd /Users/devin/repos/deepseek-harness
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
```

Result: 1 file passed, 16/16 tests passed (`oracle-input-matrix-test.log`). Especially relevant assertions:

- `input-matrix.client.spec.tsx:159-169`: an ordinary message is held in phase `sending` with draft text until Host acceptance, then clears.
- `input-matrix.client.spec.tsx:315-330`: busy submission locks Enter and renders read-only.
- `input-matrix.client.spec.tsx:332-355`: command failure with an unchanged draft rolls back/preserves it; drifted text is not overwritten.

Oracle implementation references:

- `packages/client/ui-conversation/src/client/input/machine.ts:6-9`: a message stays in the read-only editor until Host acceptance; refusal/failure returns it to editing unchanged.
- `machine.ts:131-153`: ordinary Enter occupies the one frozen slot and enters `sending`.
- `machine.ts:205-216`: accepted default-sink submission emits `commit-draft`; failure does not.
- `packages/client/ui-conversation/src/client/input/facade.ts:801-814`: commit clears committed content and cuts undo history.
- `facade.ts:853-858`: accepted attachments leave the draft; every other outcome keeps draft and attachments.
- `facade.ts:884-888`: failed sends settle with `ok:false`, preserving the draft.
- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-172`: busy machine phases make `editable=false`.
- `InputBar.tsx:489-495` plus `input/editor/ComposerContentEditable.tsx:35-42`: that editable bit reaches `contentEditable`.
- `packages/client/ui-conversation/src/client/service.ts:285-315`: local echo is registered with `beginSubmission` before the Host prompt/acceptance race.

Exact numbered extracts are in `oracle-*.txt`.

## Rust static comparison at the central commit

The Rust port has the pure submit machine and facade (`rust/crates/client/ui-core/src/composer/input_machine.rs`, `rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs`) but the integrated GPUI shell bypasses that shell for ordinary text admission and hand-manages state in `rust/apps/dsh-gpui/src/main.rs`.

Positive static parity:

- `main.rs:11077-11079` rejects a second ordinary submission while `composer_submitting`.
- `main.rs:11083-11119` registers a local echo (`begin_text_submission` / `begin_submission`) before awaiting `session.prompt`, with the same accept-before-response shape as the oracle.
- `main.rs:11141-11159` does not clear the draft on failure; it records an error and only clears in the admitted branch.
- `main.rs:11153-11158` replaces the editor with `Draft::new("")` on successful clear. Because `ComposerInput::set_draft` replaces the whole `Draft` (`composer_view.rs:54-57`) and a new `Draft` has empty undo/redo stacks (`draft_state.rs:24-31`), the happy-path clear itself cuts undo history.
- `u119c/input_bar.rs:159-167` derives `editable=false` for `Adjudicating`, `Submitting`, and `Sending`; `u119c/input_bar.rs:428-445` uses that to ignore Enter.

Numbered extracts are in `rust-*.txt`; the mechanical checker output is `static-analysis.json` and `static_compare.out`.

## Defects

### D1 — in-flight draft remains editable instead of immutable/read-only (high)

Rust derives `editable=false` during `Sending`, but that value is used only for focus and submit gating. `ComposerInput` has no editable/read-only/can-edit gate at all. Its keyboard and platform input paths continue to mutate the draft:

- newline insertion: `composer_view.rs:108-110`
- delete/backspace: `composer_view.rs:171-173`
- undo/redo: `composer_view.rs:179-188`
- cut/paste: `composer_view.rs:191-207`
- ordinary/native input text: `composer_view.rs:312-320`
- IME marked text: `composer_view.rs:323-332`

The editor remains mounted and focused (`input_bar.rs:792-799`); the card merely avoids refocusing it when `editable` is false (`input_bar.rs:821-829`). This violates the oracle's read-only `contentEditable=false` state.

Reproduction: start a text submission that remains awaiting Host admission. While Send is in the sending state, type characters, paste, delete, cut, undo, or use IME in the composer. Rust applies the mutation; the oracle rejects it while read-only.

### D2 — accepted submission does not clear committed text after any in-flight drift (high)

`main.rs:11152` clears only when the current composer text is byte-identical to the original submitted text:

```rust
if admitted && this.composer_draft_text(cx) == draft_text {
```

Any mutation enabled by D1 makes the comparison false, so the already-sent prompt remains in the composer. Oracle default-sink success always emits `commit-draft` (`machine.ts:211`) and the facade clears the committed editor content/history (`facade.ts:806-814`).

Reproduction: submit `hello`; before Host acceptance append ` world` (possible because of D1). When the Host accepts, Rust leaves `hello world` in the composer. The oracle's committed content is cleared.

## Pass/fail matrix

| Check | Status | Evidence |
|---|---|---|
| Local echo registered before Host prompt round-trip | static pass; runtime pending | `main.rs:11083-11119`, oracle `service.ts:285-315` |
| One ordinary submission in flight; repeat Enter/click locked | static pass; runtime pending | `main.rs:11077-11079`, `u119c/input_bar.rs:428-445` |
| Draft immutable/read-only while sending | **fail — D1** | unguarded `ComposerInput` mutation paths |
| Accepted default submission clears committed draft | **fail — D2** | exact-equality conditional in `main.rs:11152` |
| Failed/refused submission preserves draft for correction | static pass with D1 caveat; runtime pending | no commit/clear on failure branch |
| Successful clear cuts undo history | static pass; runtime pending | whole `Draft` replacement with empty history |
| Failure is visibly surfaced | static partial; runtime pending | Rust uses transcript/runtime error row, not composer notice (`facts.notice: None`) |

## Runtime evidence status

Runtime GUI validation did **not** complete because `/tmp/dsh40-ui-lock` remained actively held by other fleet lanes (`settings-permission-popovers`, then `stop-click-cancel`) and fleet policy forbids stealing an active lock. The lane’s driver (`runtime_validate.py`) was launched only after hash verification, waited for the lock without launching any GUI process, and was terminated before GUI acquisition; see `runtime-lock.log`. No screenshot is therefore used as pass/fail evidence. This does not weaken the two defects: they are direct source-level contradictions of the mechanical oracle contract, and the focused oracle matrix passed 16/16. No stale binary was used.

## Commands run

Exact commands are represented in:

- `commits.txt` — commit/oracle freshness commands and results.
- `manifest-poll.log` — once-per-minute manifest polling.
- `binary-verification.log` — SHA-256/mtime verification.
- `oracle-input-matrix-test.log` — exact focused oracle test command and output.
- `static_compare.py` / `static_compare.out` — mechanical static checker.
- `runtime_validate.py` / `runtime-actions.jsonl` — runtime driver and exact GUI actions when available.

No product source was edited; no commit, push, branch switch, PR, cargo build, dependency install, or worktree was performed by this lane.
