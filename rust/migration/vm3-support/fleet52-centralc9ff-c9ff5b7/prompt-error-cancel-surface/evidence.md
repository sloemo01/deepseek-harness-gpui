# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Overall status: **fail**
- Exact candidate validated: `c9ff5b7565c004d124b2c523119c712b01256938`
- Candidate commit subject/time: `Reuse shared Agent presets cards in the browser`, `2026-11-29 01:55:39 -0800`
- Exact-source method: `git show` / `git grep` against the commit object only. The mutable parent checkout remained on another HEAD and was not switched, edited, committed, or pushed.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence captured: 2026-11-29T10:01:59Z-10:09Z
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Static machine facts: [`static-analysis.json`](static-analysis.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt)

## Verdict

The fleet45 defect is **residual** at exact candidate `c9ff5b7565c004d124b2c523119c712b01256938`. The Rust object layer still correctly records a failed stop in `prompt_error` with op `Stop`, but the GPUI application still never consumes `prompt_error`, still hardcodes the composer's `toast` fact to `None`, and still writes cancel failure text into `runtime.error`, which the transcript projection appends as a permanent `Row::Error`. The actual failure copy also remains reversed (`code: message`) relative to the oracle's `message (code)`.

This is not copied from older fleet evidence. The exact candidate was independently inspected. In addition, a focused diff from the latest prior lane candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` to `c9ff5b7565c004d124b2c523119c712b01256938` is empty for all five relevant files (`main.rs`, `session.rs`, `wire.rs`, `prompt_error.rs`, `input_bar.rs`); see [`logs/fleet51-to-candidate-focused-diff.log`](logs/fleet51-to-candidate-focused-diff.log). Central c9ff's unrelated application/stream/settings remediation did not repair this routing.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:378-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; when the remote result is not ok it writes `{ op: 'stop', error }` to `promptError` and marks the session dirty.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are ordinary failures whose transient banner is their only surface. Ordinary copy is exactly `` `${error.message} (${error.code})` ``; writer-held and attachment-invalid failures have special copy.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60`: the keyed `Toast` holds for 3000 ms, fades for 1000 ms, then calls `onDone` so the owner unmounts it.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." The oracle does not append a transcript error row for this failure.
6. Oracle tests confirming this surface are excerpted from `packages/api/session-controller/tests/session.client.spec.ts` and `packages/client/ui-conversation/tests/input-bar.client.spec.tsx` in [`excerpts/oracle.txt`](excerpts/oracle.txt).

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

`SessionSnapshot` exposes `prompt_error` at `session.rs:137` and populates it at `session.rs:401`. This object-layer part passes.

### Fail: the GPUI app never projects promptError into the composer

The exact-commit mechanical grep in [`logs/component-wiring-grep.log`](logs/component-wiring-grep.log) finds **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at the candidate.

A close formatting port exists but is dead production code:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` formats ordinary failures as `message (code)` and implements the writer-held/attachment special cases.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:82` defines `facts.toast` and `input_bar.rs:787-804` renders it.

No production app caller wires either piece to `Session.prompt_error`. The production projection at `rust/apps/dsh-gpui/src/main.rs:19082-19083` still says:

```rust
notice: None,
toast: None,
```

Therefore the oracle-required composer surface is unreachable regardless of what the object layer recorded.

### Latent fail: native toast lifecycle still is not oracle-equivalent

Even if an owner later populated `facts.toast`, the renderer at `input_bar.rs:787-804` is only a static inline row. Exact grep for `timer`, `fade`, `dismiss`, `on_done`, and `Toast` in that file yields only the `toast` field/render hits, no transient lifecycle implementation. The oracle requires a 3s hold + 1s fade + done/unmount cycle. This remains latent behind the primary unwiring and is tracked inside PE-CANCEL-1 rather than as a separate user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13691-13704` implements `stop_composer`. If `session.cancel().await` returns an error, it writes:

```rust
runtime.error = Some(error.to_string());
```

The conversation projection reads `runtime_state.error.clone()` into `runtime_error` at `main.rs:19302-19304`. The transcript builder then appends it at `main.rs:19956-19961`:

```rust
if let Some(error) = runtime_error {
    transcript_rows.push(Row::Error {
        seq: 0,
        text: error,
    });
}
```

That is permanent transcript content, the opposite routing from the oracle's transient composer-only publication.

The copy is also wrong on the actual path. `RemoteFailure` Display is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`; the oracle requires `message (code)`. The correct formatter exists in dead `prompt_error.rs` code, not in the routed path.

## Runtime freshness and serialization

Binary verification is in [`logs/binary-verification.json`](logs/binary-verification.json), [`binary-verification.json`](binary-verification.json), and [`logs/build-manifest.snapshot.json`](logs/build-manifest.snapshot.json):

- Manifest path: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`
- Manifest candidate commit: exactly `c9ff5b7565c004d124b2c523119c712b01256938`
- Manifest built at: `2026-11-29T09:59:45.796335+00:00`
- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40` — matched; size 58,411,904 matched
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746` — matched; size 59,335,840 matched
- Verification time: `2026-11-29T10:04:47.326355Z` in `runtime-actions.jsonl` (also independently verified at `2026-11-29T10:02:21.244778Z` in `logs/binary-verification.json`)

A runtime driver was prepared from the prior lane's failure-injection harness and pointed at the exact fleet52 paths, commit, temp directory, and mandatory lock `/tmp/dsh52-runtime-lock`. It started at `2026-11-29T10:04:47.263393Z` after verifying the fresh binaries. It never acquired the serialized lock: observations in [`logs/runtime-lock.log`](logs/runtime-lock.log) show continuous ownership by other active fleet lanes (`slash-catalog-residual`, `composer-submit-draft-paste`, `sync-session-multiclient-residual`, `memory-payload-node-attribution`, `stop-click-cancel-residual`, then `memory-base-light`). The lane waiter was deliberately terminated at `2026-11-29T10:07:51Z` before acquisition. It never wrote the owner file, never launched `dsh`/`dsh-gpui`, never created its isolated temp tree, and never stole or removed another lane's lock. Driver exit code `143` records that termination. There are therefore no launch times or screenshot times and no new screenshots in this lane.

The fail verdict does not depend on runtime. The exact-source routing chain is direct: `prompt_error` cannot reach the composer because the app never reads it and passes `toast: None`; the same failure is explicitly stored in `runtime.error` and appended to transcript rows. A GUI launch cannot alter those static wiring facts. A true cancel-failure reproduction additionally requires inducing a backend cancel RPC failure; the prepared harness would have done so by killing only the supervised host child, but runtime serialization prevented measurement without contaminating other lanes.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual** (same defect as fleet45/fleet46/fleet48/fleet50/fleet51 `prompt-error-cancel-surface/PE-CANCEL-1`; fleet47 additionally confirmed no composer toast at runtime on its older candidate)
- Not fixed by central c9ff: relevant files are byte-for-byte unchanged from the fleet51 candidate in the focused diff, and exact c9ff source independently shows the same routing.
- New defects: none identified in this lane.

Reproduction:

1. Open a GPUI session with an active/running turn.
2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure, for example by killing only the supervised host child immediately before Stop.
3. Click the composer Stop control.
4. Oracle expectation: a transient composer toast shows `<message> (<code>)`, holds 3s, fades 1s, and no transcript error row is added for the cancellation failure.
5. Candidate exact-source behavior: no composer toast can appear because the application never reads `prompt_error` and always passes `toast: None`; the failure is written to `runtime.error` and appended as transcript `Row::Error` with `code: message` formatting.

## Artifact and cleanup discipline

Only small scripts, logs, JSON, and exact source excerpts are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. The runtime driver never created `/tmp/dsh52-prompt-error-cancel-surface`; the path was absent after the waiter terminated. The temporary `__pycache__` produced by syntax-checking the artifact-local driver was removed. No product source was edited, no branch was switched, no commit/push/PR occurred.
