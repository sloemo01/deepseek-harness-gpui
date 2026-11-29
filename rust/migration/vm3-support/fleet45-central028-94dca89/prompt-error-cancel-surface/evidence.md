# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Overall status: **fail**
- Exact candidate validated: `94dca89161d346718661593dcac0d0b06be36273` (`git show`/`git grep` against the commit only; no checkout switch or product edit)
- Candidate commit timestamp: `2026-11-28 21:51:08 -0800`
- Fleet45 manifest central integration: `028c2cb85`; manifest validation head exactly matches the candidate
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence captured: 2026-11-29T06:01Z-06:08Z
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt)

## Verdict

The fleet44 defect is **residual** at the exact fleet45 candidate. The lower-level Rust `Session.cancel()` still records a failed stop as `prompt_error` with `PromptOperation::Stop`, matching the oracle's object layer. The GPUI application still never consumes that field: mechanical exact-commit grep finds zero `prompt_error`/`PromptError`/`promptError` hits anywhere under `rust/apps`. The production `InputBarFacts` projection still hardcodes `toast: None`, so the composer toast surface cannot appear. In parallel, the stop-click failure branch still writes the failure into `runtime.error`, and the transcript builder still appends `runtime.error` as a permanent `Row::Error`.

The focused fleet44-to-fleet45 diff confirms that this is not a fixed-then-misclassified artifact: `session.rs` and `prompt_error.rs` are unchanged, and although `main.rs` gained 166 unrelated lines, the focused diff for `toast: None`, `session.cancel` failure handling, `runtime.error = Some(failure)`, and `Row::Error` is empty.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:378-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on a business failure it stores `{ op: 'stop', error }` in `promptError` and marks the session dirty. Oracle tests at `packages/api/session-controller/tests/session.client.spec.ts:918` and `1151` pin this behavior; `1312` pins no promptError after successful cancel.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comment states that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,75-100`: a keyed `Toast` is an alert that holds 3000 ms, fades 1000 ms, then calls `onDone`; the composer test at `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` in that alert with no Retry transaction UI.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." The oracle does not write a transcript row for this failure.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-632` mirrors the oracle object-layer transition. On `Err(error)` it stores:

```rust
self.lock().prompt_error = Some(PromptError {
    op: PromptOperation::Stop,
    error: error.clone(),
});
self.mark_dirty();
```

`SessionSnapshot` exposes `prompt_error` (`session.rs:137`) and populates it (`session.rs:401`). This part passes.

### Fail: the GPUI app never projects promptError into the composer

Exact-commit grep output is in [`logs/static-grep.log`](logs/static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `94dca89161d346718661593dcac0d0b06be36273`.

The close port exists but is dead code:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:57-75` formats ordinary failures as `message (code)`.
- `prompt_error.rs:92-125` implements the object-identity publication machine.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:86` has a `facts.toast` input and `input_bar.rs:874-891` renders it.

No app caller wires either piece. The production projection at `rust/apps/dsh-gpui/src/main.rs:19048-19049` still says:

```rust
notice: None,
toast: None,
```

Thus the oracle-required composer surface is unreachable.

### Additional latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static row (`input_bar.rs:874-891`). Exact grep finds no timer, fade, or dismissal logic in that file, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this is latent behind the primary unwiring rather than a separately observable user defect in this lane, but it means simply setting the field once would still not complete oracle parity unless the owner times removal or the component implements the lifecycle.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13497-13536` invokes `session.cancel()`. In the failure branch (`main.rs:13521-13530`) it writes:

```rust
runtime.error = Some(failure);
```

The transcript renderer consumes that state at `main.rs:19945-19950`:

```rust
if let Some(error) = runtime_error {
    transcript_rows.push(Row::Error {
        seq: 0,
        text: error,
    });
}
```

That is permanent transcript content, the opposite routing from the oracle's transient composer-only publication.

The copy is also wrong on the actual path. The candidate uses `error.to_string()` (`main.rs:13524`), and `RemoteFailure` Display is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. The oracle requires `message (code)`. The correct formatter exists in dead `prompt_error.rs` code, not in the routed path.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet44 overlap: **residual** (same defect as fleet44 `prompt-error-cancel-surface` PE-CANCEL-1; also same substance as earlier stop/cancel surface overlaps)
- Not fixed by wave26/central028: relevant routing lines are unchanged; only unrelated `main.rs` insertions appear in the focused diff
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business failure such as `session/agent-busy` or `session/not-running`.
  3. Click the composer Stop control.
  4. Oracle expectation: a transient composer toast shows `<message> (<code>)`; no transcript error row is added for the cancellation failure.
  5. Candidate exact-source behavior: no composer toast can appear because the application never reads `prompt_error` and always passes `toast: None`; the failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness and serialization

Binary verification is in [`logs/binary-verification.json`](logs/binary-verification.json):

- Manifest path: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- Manifest candidate/validation head: exact candidate match
- Manifest built at: `2026-11-29T06:01:22.763363+00:00`
- `dsh` sha256 matched: `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`
- `dsh-gpui` sha256 matched: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`
- Both sizes and mtimes matched the manifest.

Runtime-lock events are in [`logs/runtime-lock.log`](logs/runtime-lock.log) and [`runtime/timestamps.log`](runtime/timestamps.log). At 06:03:45Z the lane found a dead-owner lock left by `commands-goal-plan-permission-residual` (pid 8521 not present), removed that stale lock, and briefly wrote its own owner file from the preflight shell; no app process was launched under it. At 06:04:26Z the runtime script removed that dead preflight owner but lost the atomic re-acquisition race to an active lane. A second non-stealing waiter using only atomic `mkdir` ran from 06:07:15Z to 06:10:04Z while the serialized lock remained occupied by other active fleet lanes (`memory-payload-node-attribution`, `memory-base-light`, `workspace-relaunch-autoselect`, then `sync-session-multiclient-residual` in the observations). The waiter was terminated before acquisition, and **no dsh/dsh-gui/app process was launched by this lane**. No active owner's lock was stolen or removed.

Because no runtime process launched, there are no lane screenshots. Even a launch smoke would not exercise the defect: a true cancel-failure surface reproduction requires forcing the backend cancel RPC to return a business failure, which the uninstrumented production binary cannot do. The fail verdict does not depend on runtime; it follows directly from exact-source routing.

## Artifact and cleanup discipline

Only small logs, scripts, JSON, and source excerpts are in this artifact directory (no screenshots because no runtime launch occurred). No binaries, node_modules, target directories, payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched. No isolated profile payload was created because the runtime waiter never acquired the lock; `/tmp/dsh45-prompt-error-profile-*` was checked/removed only within the lane's temp scope.
