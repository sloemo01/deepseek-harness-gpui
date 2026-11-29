# Lane prompt-error-cancel-surface — fleet58 central 725e33f2

## Verdict

**FAIL — PE-CANCEL-1 is RESIDUAL at exact candidate
`725e33f29b3c3e336fa9aade145c7de68d95701b`.** The GPUI composer surface still
never consumes `Session.prompt_error`; the production input facts hardcode
`toast: None`; and a stop/cancel failure is still written to `runtime.error` and
rendered as a transcript `Row::Error` with copy ordered `code: message` rather
than the oracle toast copy `message (code)`.

Classification vs fleet45/fleet57: **residual**, not fixed and not new. This is
not a blind carry-forward: every cited site below was re-read with `git show` at
exact commit `725e33f29b3c3e336fa9aade145c7de68d95701b`, and the post-fleet57
relevant-file diff was mechanically searched for routing terms.

## Binary/runtime freshness

- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`
- Manifest candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (exact match)
- Manifest built_at: `2026-11-29T14:26:27.184922+00:00`, build_exit 0
- `/tmp/dshcentralrel-target/release/dsh-gpui` sha256
  `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size
  60798768 — exact sha256/size match.
- `/tmp/dshcentralrel-target/release/dsh` sha256
  `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size
  62089632 — exact sha256/size match.
- Actual executable mtimes are `2026-11-29T14:26:10Z` (`dsh-gpui`) and
  `2026-11-29T14:26:05Z` (`dsh`), a few seconds before the manifest's
  manifest-recorded mtimes (`14:26:27`); see `binary-verification.json`.
- Validation completed statically at `2026-11-29T14:31:31.498205Z`. No app process was launched, so
  there is no launch time or screenshot time and `/tmp/dsh58-runtime-lock` was
  not acquired.

Runtime GUI driving is unnecessary for this verdict rather than merely omitted:
the production owner hardcodes `toast: None`, no code under `rust/apps` reads
`prompt_error`, and the stop failure path unconditionally writes the failure to
`runtime.error`. Consequently a promptError composer toast is impossible in the
shipped binary and the transcript misroute is deterministic; no runtime
observation could contradict that wiring absence.

## Exact-candidate evidence

All candidate line numbers below are at exact commit
`725e33f29b3c3e336fa9aade145c7de68d95701b`; excerpts are in
`source-excerpts.txt`.

1. **Zero app-shell consumption of promptError.**
   `git grep -n -E 'prompt_error|PromptError|promptError|prompt_error_toast_text' 725e33f2 -- rust/apps`
   returns no matches (`grep-evidence.txt`). The correct copy helpers exist only
   in client crates and tests/re-exports, not in the app owner.

2. **The object/controller layer still correctly publishes the failure.**
   `rust/crates/api/session-controller/src/units/u003/session.rs:111-141`
   defines `PromptError` and snapshot field `prompt_error`; lines 392-405 pass
   it through the snapshot; lines 608-633 implement `cancel()`. On `Err`, lines
   625-630 set `state.prompt_error = Some(PromptError { op: PromptOperation::Stop, error })`
   and line 630 marks dirty. This matches oracle
   `packages/api/session-controller/src/client/sessions/session.ts:378-388`.

3. **Composer projections omit promptError.**
   `rust/apps/dsh-gpui/src/main.rs:935-957` defines and fills
   `ComposerProjectionValues` with only `session_stats`, `token_usage`,
   `context_pressure`, and `context_breakdown`; no prompt error is projected or
   retained for composer use.

4. **Production composer facts hardcode the toast off.**
   `rust/apps/dsh-gpui/src/main.rs:19083-19132` constructs the per-frame
   `InputBarFacts`; lines 19123-19124 are literally `notice: None` and
   `toast: None`. The initial construction at lines 5010-5018 uses
   `..InputBarFacts::default()`, so it also starts with no toast. There is no
   production `toast: Some(_)` path for prompt errors.

5. **The toast renderer exists but is unreachable for this surface.**
   `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:81-82`
   defines `notice`/`toast` fact slots and lines 787-800 render a toast when
   `facts.toast` is `Some`. `rust/crates/client/ui-core/src/states.rs:436-456`
   has correct oracle-style copy (`writer-held`, attachment reasons, otherwise
   `message (code)`), and `u119c/prompt_error.rs` has another correct helper,
   but neither helper is referenced from `rust/apps`.

6. **Cancel failure is misrouted to transcript state.**
   `rust/apps/dsh-gpui/src/main.rs:13584-13598` `stop_composer` calls
   `session.cancel().await`; on `Err`, lines 13591-13593 set
   `runtime.error = Some(error.to_string())` and notify. Then
   `main.rs:20136-20142` appends `Row::Error { seq: 0, text: error }` to
   `transcript_rows` whenever `runtime_error` exists. The oracle deliberately
   swallows the direct stop rejection because “Stop failure is published
   through Session promptError” (`packages/client/ui-conversation/src/client/apply.ts:262-266`);
   it does not create a transcript error row.

7. **Copy order is also wrong in the misrouted row.**
   `rust/crates/api/session-controller/src/units/u003/wire.rs:126-130` implements
   `Display for RemoteFailure` as `{code}: {message}`. Oracle composer copy
   for ordinary failures is `` `${error.message} (${error.code})` `` at
   `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:131-141`.

## Oracle comparison

Oracle repo `/Users/devin/repos/deepseek-harness` HEAD is
`4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; the three referenced oracle files
are clean in that checkout.

- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`
  subscribes `useSession(s => s.promptError)`.
- `InputBar.tsx:105-141` owns the transient toast and announces promptError:
  writer-held localized recovery copy; attachment-invalid product reason copy;
  otherwise `message (code)`.
- `packages/client/ui-conversation/src/client/apply.ts:262-266` catches stop
  failure only because it is published through `Session.promptError`.
- `packages/api/session-controller/src/client/sessions/session.ts:371-388`
  publishes stop failure as `{ op: 'stop', error }`.

The Rust candidate implements the controller half but not the composer owner
half, and adds a transcript error route that the oracle does not have.

## Post-fleet57 change check

`git diff --stat 4265dcae..725e33f2` for the relevant files reports only
`rust/apps/dsh-gpui/src/main.rs` changed (261 insertions, 13 deletions). A
mechanical search of that diff for `prompt_error`, `PromptError`, `toast`,
`notice:`, `stop_composer`, `runtime.error`, and `Row::Error` returned no
matching diff lines (`grep-evidence.txt`). The exact-candidate line numbers
shifted from fleet57 (notably stop 13532→13584, facts 18925→19123, transcript
row 19935→20136) because of unrelated main.rs expansion, including the native
streaming/WebKit work, but the routing logic is unchanged.

## Reproduction

1. Open a GPUI session with a running turn.
2. Force `session/cancel` or `subagents/interruptByUser` to return a
   business/transport failure (for example disconnect the host mid-cancel).
3. Press the composer Stop control.
4. Oracle: transient composer toast `<message> (<code>)` (or the specialized
   writer/attachment copy); no transcript error row.
5. Candidate exact-source behavior: no composer toast can appear because facts
   hardcode `toast: None` and nothing in `rust/apps` reads `prompt_error`; the
   failure string `code: message` is written to `runtime.error` and rendered as
   transcript `Row::Error`.

## Pass/fail matrix and files

See `pass-fail-matrix.json`, `result.json`, `binary-verification.json`,
`grep-evidence.txt`, `source-excerpts.txt`, and `commands.log`. No product
source was edited; no commits, pushes, PRs, branch switches, builds, or copied
binaries/runtime payload state occurred.
