# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Overall status: **fail**
- Exact candidate validated: `31fa71b4669701467269b310d760e99e69779a77` (`git show`/`git grep`/`git diff` against the commit only; no checkout switch or product edit)
- Candidate commit timestamp: `2026-11-28 22:24:36 -0800`
- Candidate subject: `Deduplicate web core agent dependency`
- `ec5e99a5d` ancestry check: yes, the central visual-parity merge is an ancestor of the exact candidate
- Fleet46 manifest central integration: `ec5e99a5d`; manifest validation head exactly matches the candidate
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence captured/generated: 2026-11-29T06:34Z-2026-11-29T06:38:53.607675Z
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt)

## Verdict

The fleet45 defect is **residual** at exact candidate `31fa71b4669701467269b310d760e99e69779a77`. The lower-level Rust `Session.cancel()` still records a failed stop as `prompt_error` with `PromptOperation::Stop`, matching the oracle object layer. The GPUI application still never consumes that field: exact-commit grep finds **zero** `prompt_error`/`PromptError`/`promptError` hits anywhere under `rust/apps`. The production `InputBarFacts` projection still hardcodes `toast: None`, so the composer toast surface cannot appear. In parallel, the stop failure branch still writes the failure into `runtime.error`, and the transcript builder still appends `runtime.error` as a permanent `Row::Error`.

The comparison is not copied from fleet45: it was repeated at the exact fleet46 candidate. Mechanical fleet45-to-fleet46 comparison shows `session.rs`, `prompt_error.rs`, `input_bar.rs`, and `wire.rs` are byte-for-byte unchanged. Although `main.rs` changed substantially overall, the focused `diff -U0` for the defect tokens (`toast: None`, `runtime.error = Some(failure)`, `transcript_rows.push(Row::Error`, and `fn cancel_active_session`) is empty: those exact routing lines were not edited. Therefore wave26 plus the central ec5e99a5 visual parity merge did **not** fix this lane.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:378-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on a business failure it stores `{ op: 'stop', error }` in `promptError` and marks the session dirty. Oracle tests at `packages/api/session-controller/tests/session.client.spec.ts:918-927` and `1151-1156` pin this behavior; `1312-1319` pins no promptError after successful cancel.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comment states that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,75-100`: a keyed `Toast` is an alert that holds 3000 ms, fades 1000 ms, then calls `onDone`; the composer test at `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` in that alert and expects it gone after 4000 ms.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." The oracle does not write a transcript row for this failure.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-632` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error: error.clone() }` and calls `mark_dirty()`. `SessionSnapshot` exposes `prompt_error` at `session.rs:137` and populates it at `session.rs:401`.

### Fail: GPUI never projects promptError into the composer

Exact-commit grep output is in [`logs/static-grep.log`](logs/static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `31fa71b4669701467269b310d760e99e69779a77`.

The close port exists but is dead code:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:57-75` formats ordinary failures as `message (code)`.
- `prompt_error.rs:92-125` implements the object-identity publication machine.
- `rust/crates/client/ui-core/src/states.rs:436-456` has a second correct copy formatter.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:86` has a `facts.toast` input and `input_bar.rs:874-891` renders it.

No app caller wires any of these pieces. `PromptErrorToastMachine` occurs only in its own module/tests and exports; `prompt_error_toast_text` occurs only in `ui-core` and its tests. The production projection at `rust/apps/dsh-gpui/src/main.rs:19122-19123` still says:

```rust
notice: None,
toast: None,
```

Thus the oracle-required composer surface is unreachable.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13693-13731` invokes `session.cancel()`. In the failure branch (`main.rs:13719-13727`) it writes:

```rust
runtime.error = Some(failure);
```

The render state clones that field at `main.rs:19335-19336`, and the transcript builder consumes it at `main.rs:20019-20024`:

```rust
if let Some(error) = runtime_error {
    transcript_rows.push(Row::Error {
        seq: 0,
        text: error,
    });
}
```

That is permanent transcript content, the opposite routing from the oracle's transient composer-only publication.

The copy is also wrong on the actual path. The candidate uses `error.to_string()` (`main.rs:13720`), and `RemoteFailure` Display is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. The oracle requires `message (code)`. Correct formatting exists only in dead prompt-error helper code, not in the routed path.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static row (`input_bar.rs:874-891`). Exact grep finds no timer, fade, or dismissal logic in that file, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this is latent behind the primary unwiring rather than a separately observable user defect in this lane; it is recorded in the matrix as latent-fail rather than increasing the defect count.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual** (same defect as fleet45 `prompt-error-cancel-surface` PE-CANCEL-1)
- Not fixed by wave26/central ec5e99a5: relevant source files are unchanged and focused `main.rs` defect-token diff is empty
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business failure such as `session/agent-busy` or `session/not-running`.
  3. Click the composer Stop control.
  4. Oracle expectation: a transient composer toast shows `<message> (<code>)`; no transcript error row is added for the cancellation failure.
  5. Candidate exact-source behavior: no composer toast can appear because the application never reads `prompt_error` and always passes `toast: None`; the failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness and serialization

Binary verification is in [`logs/binary-verification.json`](logs/binary-verification.json):

- Manifest path: `/Users/devin/dsh-fleet46-runtime/build-manifest.json`
- Manifest candidate/validation head: exact candidate match
- Manifest built at: `2026-11-29T06:28:47.371348+00:00`
- `dsh` sha256 matched: `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`
- `dsh-gpui` sha256 matched: `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`
- Both sizes matched the manifest; mtimes correspond to the manifest values.

No runtime app was launched. `/tmp/dsh46-runtime-lock` was occupied by other fleet lanes whenever inspected (first observed as `stop-click-cancel-residual` pid 75513 at 06:36Z; artifact-time owner was `memory-payload-node-attribution` pid 74244); this lane did not steal, remove, or alter it. Because no `dsh`/GUI process was launched, the runtime serialization lock was not needed for this lane. Even a launch smoke would not exercise the defect: a true reproduction requires forcing the backend cancel RPC to return a business failure, which the uninstrumented production binary cannot do. The fail verdict rests on direct exact-source routing evidence, not on absence of runtime evidence. Consequently `binary_built_at` is intentionally empty in the lane-level structured result because this is a static-only validation; the verified manifest build time is recorded here.

## Artifact and cleanup discipline

Only small logs, JSON, and source excerpts are in this artifact directory. No screenshots exist because no runtime launch occurred. No binaries, node_modules, target directories, payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched. No temporary isolated profile or extraction tree was created.
