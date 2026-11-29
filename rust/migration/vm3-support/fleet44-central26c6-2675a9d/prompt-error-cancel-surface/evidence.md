# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Overall status: **fail**
- Exact candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`git show` only; the mutable parent checkout was not switched or edited)
- Manifest central integration commit: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence captured: 2026-11-29T05:21Z-05:29Z
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt)

## Verdict

fleet40's promptError-surface defect is **residual**, not fixed, at the exact candidate. The lower-level Rust Session still correctly records cancellation failures as `prompt_error` with `PromptOperation::Stop`, but the GPUI application never reads that state. The composer facts passed to the native InputBar still hardcode `toast: None`; the otherwise close `prompt_error_text` / `PromptErrorToastMachine` port remains dead code in `rust/apps`. The shell then writes cancellation failure text into `runtime.error`, and the conversation renderer appends that as a transcript `Row::Error`. That is the opposite routing of the oracle, whose Stop/cancel rejection is swallowed after publication through `Session.promptError` and announced as a transient composer toast.

No source files were edited.

## Oracle contract mechanically extracted

Oracle references (line numbers in the oracle checkout):

1. `packages/api/session-controller/src/client/sessions/session.ts:378-388`: `cancel()` routes through subagent interrupt or `session.cancel`; on a business failure it stores `{ op: 'stop', error }` in `promptError` and marks the session dirty. Tests at `tests/session.client.spec.ts:918-927` and `1151-1156` pin this behavior.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer self-selects `s.promptError`.
3. `InputBar.tsx:123-141`: prompt failures are ordinary transient failures; ordinary copy is `` `${error.message} (${error.code})` ``. The comment explicitly says the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447`: the keyed `Toast` renders and dismisses; the test at `tests/input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` in an alert that fades, with no Retry button.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: Stop rejection is intentionally swallowed because "Stop failure is published through Session promptError." No transcript row is written by the oracle for this failure.

## Exact-candidate Rust/GPUI findings

### Partial pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-632` mirrors the oracle's object-layer state transition. On `Err(error)` it assigns:

```rust
self.lock().prompt_error = Some(PromptError {
    op: PromptOperation::Stop,
    error: error.clone(),
});
self.mark_dirty();
```

This part remains paritous.

### Fail: GPUI never projects promptError into the composer

Mechanical exact-commit grep (`logs/static-grep.log`) found **zero hits** for `prompt_error` or `PromptError` under `rust/apps/dsh-gpui` and `rust/apps/dsh`. The only uses of `PromptErrorSurface`, `PromptErrorToastMachine`, and `prompt_error_text` are inside `rust/crates/client/ui-conversation` and migration notes/tests; there is no application caller.

At `rust/apps/dsh-gpui/src/main.rs:18887-18888`, the production `InputBarFacts` construction still says:

```rust
notice: None,
toast: None,
```

The native InputBar does have a renderer for `facts.toast` (`rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:874-890`), and the copy/identity helper exists (`u119c/prompt_error.rs:57-75`, `92-125`), but neither can run because the owner never supplies the state.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13336-13375` invokes `session.cancel()`. In the failure branch (`main.rs:13360-13369`) it writes `runtime.error = Some(failure)`. That state is consumed by the conversation renderer at `main.rs:19779-19784`:

```rust
if let Some(error) = runtime_error {
    transcript_rows.push(Row::Error { seq: 0, text: error });
}
```

Thus a failed cancel becomes permanent transcript content rather than the transient composer publication required by the oracle.

The copy is additionally not the oracle surface copy. The shell uses `error.to_string()` (`main.rs:13363`), whose session wire implementation is `write!(f, "{}: {}", self.code, self.message)` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129` (`code: message`), while the oracle toast requires `message (code)`. This copy mismatch is secondary because the primary defect is the wrong surface.

## Defect

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet40 overlap: **residual** (same substance as fleet40 `stop-click-cancel` SCC-1 and `double-escape-cancel` D3; line numbers shifted after the wave26/central integration, but the routing is unchanged)
- Reproduction:
  1. Open a session with an active/running turn in GPUI.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business failure such as `session/agent-busy` or `session/not-running`.
  3. Click the composer Stop control (or use any keyboard cancel path once that separate lane's residual is fixed).
  4. Oracle expectation: a transient composer toast shows `<message> (<code>)`; no transcript error row is added for the cancellation failure.
  5. Candidate behavior by exact-source inspection: no composer toast can appear because `toast` is always `None`; the failure is appended to the transcript through `runtime.error` as `Row::Error`, with `code: message` formatting.

## Runtime freshness and serialized runtime evidence

The fleet44 manifest was present and exact for candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`:

- `dsh-gpui` sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` — matched
- `dsh` sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` — matched
- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- verification log: [`logs/binary-verification.json`](logs/binary-verification.json)

Runtime lock/launch timeline:

- Two lock owners encountered before measurement had dead owner pids; stale-lock observations and removals are recorded in [`logs/runtime-lock.log`](logs/runtime-lock.log). No active owner's lock was stolen.
- Measurement lock owner: lane `prompt-error-cancel-surface`, pid `33098`
- `dsh-gpui` launched: `2026-11-29T05:25:44Z`, pid `33110`
- Screenshots: `2026-11-29T05:25:53Z` launch, `2026-11-29T05:25:58Z` typed probe, `2026-11-29T05:26:07Z` after submit
- Lock released: `2026-11-29T05:26:08Z`
- Process ended and isolated profile `/tmp/dsh44-prompt-error-profile-33098` was removed after measurement.

Runtime outcome: the binary launched successfully ([`runtime/00-launch.png`](runtime/00-launch.png)), but the first automated input probe occurred before backend/workspace readiness; the text was not admitted and no prompt/cancel failure surface was exercised ([`runtime/01-typed.png`](runtime/01-typed.png), [`runtime/02-after-submit.png`](runtime/02-after-submit.png)). Runtime behavioral reproduction is therefore inconclusive and is **not** the basis for the verdict. The exact-source integration gap is direct and decisive: no caller exists for the promptError surface, while the cancel failure path explicitly writes a transcript-row source.

## Artifact/cleanup discipline

Only screenshots, small logs, scripts, JSON, and source excerpts are in this artifact directory. No binaries, node_modules, target directories, payload caches, or extracted runtime state were copied. The isolated temp profile was deleted. The parent repositories were not edited, committed, pushed, or branch-switched.
