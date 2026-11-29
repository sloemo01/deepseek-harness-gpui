# prompt-error-cancel-surface — fleet56 central 71192adb

Lane: `prompt-error-cancel-surface`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (`gpui-rust-rewrite` snapshot; commit time `2026-11-29T04:54:52-08:00`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T13:16:42.006659Z`

## Verdict

**FAIL — PE-CANCEL-1 is residual at exact candidate 71192adb.** The Rust object layer correctly publishes cancel failures into `SessionSnapshot.prompt_error` with `op=Stop`, but the GPUI application still never reads or projects that field. Production composer facts still hardcode `toast: None`, and `stop_composer` still writes `error.to_string()` into `runtime.error`, which the transcript renderer appends as `Row::Error`. This is the inverse of the TypeScript oracle surface: a transient composer toast with `message (code)` copy and no transcript row.

The focused candidate delta since fleet55 central `973e2052` does **not** touch this behavior. `rust/crates/api/session-controller/src/units/u003/session.rs`, `wire.rs`, `ui-conversation/prompt_error.rs`, and `ui-core/states.rs` are byte-identical; focused `stop_composer`, hardcoded-facts, runtime-error-row, and toast-renderer regions are byte-identical (`focused-comparison.json`). The only `input_bar.rs` delta is an unrelated `debug_selector` on the composer card; the `main.rs` delta is question-reply copy feedback, remote-connection settings rows, and tests, not promptError wiring.

## Oracle contract

Exact excerpts are in [`oracle-excerpts.txt`](oracle-excerpts.txt):

1. `packages/api/session-controller/src/client/sessions/session.ts:371-388`: failed `cancel()` stores `{ op: 'stop', error }` in `promptError` and marks the snapshot dirty.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: composer subscribes with `useSession(s => s.promptError)`.
3. `InputBar.tsx:123-141`: ordinary failures use `${error.message} (${error.code})`; specialized writer/attachment copy is handled separately.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,73-101`: keyed transient top banner, 3s hold + 1s fade, `role=alert`, then unmount.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: the stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." No transcript error row is the oracle surface.
6. Oracle tests: `session.client.spec.ts:918-927,1151-1156,1312-1319` and `input-bar.client.spec.tsx:2123-2134` (ordinary copy `boom (session/agent-busy)` and disappearance after 4s).

## Exact-candidate Rust/GPUI findings

Exact immutable candidate excerpts are in [`rust-exact-excerpts.txt`](rust-exact-excerpts.txt).

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-633` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error }` and marks dirty. `SessionSnapshot` exposes `prompt_error` at `session.rs:137` and projects it at `session.rs:401`.

### Fail: GPUI never projects promptError into the composer

Exact-commit grep output is in [`static-grep.log`](static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `71192adb8480ad4c6102f808a241edc620829e61`.

Correct copy/helper code exists but remains dead for production wiring:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` formats ordinary failures as `message (code)`.
- `rust/crates/client/ui-core/src/states.rs:439-456` has another correct copy helper.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:787-805` can render `facts.toast` when supplied.

[`helper-use-grep.log`](helper-use-grep.log) shows `prompt_error_text`, `prompt_error_toast_text`, and `PromptErrorSurface` are referenced only by exports, tests, and migration evidence—not by `rust/apps` production wiring. The production projection at `rust/apps/dsh-gpui/src/main.rs:18925-18926` still says `notice: None, toast: None`. The retained typed composer projection struct at `main.rs:930-957` likewise contains stats/token/context fields only, with no promptError seat.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static inline row (`input_bar.rs:787-805`). Exact source contains no timer/fade/dismiss logic there, while the oracle `Toast` holds, fades, portals, exposes `role=alert`, and unmounts through `onDone`. Because `facts.toast` is always `None`, this remains latent behind the primary unwiring rather than a separately counted user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13530-13543` invokes `session.cancel()`. In the failure branch (`main.rs:13536-13539`) it writes `runtime.error = Some(error.to_string())`. The transcript renderer extracts that state at `main.rs:19262-19282` and appends `Row::Error` at `main.rs:19935-19940`. That is transcript-row routing, the opposite surface from the oracle's transient composer-only publication.

Copy is also wrong on the routed path: `error.to_string()` uses `RemoteFailure` Display, which is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. Oracle copy is `message (code)`.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual**
- fleet54 overlap: **residual**
- fleet55 overlap: **residual; focused implementation byte-identical at 71192adb**
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure.
  3. Click the composer Stop control.
  4. Oracle expectation: transient composer toast `<message> (<code>)`; no transcript error row.
  5. Candidate exact-source behavior: no composer toast can appear because the app never reads `prompt_error` and always passes `toast: None`; failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness, serialization, and result

Binary verification is in [`binary-verification.json`](binary-verification.json): manifest candidate exact, built at `2026-11-29T13:05:31.842708+00:00`, sha256/size matched for both binaries at `2026-11-29T13:14:19.402571Z`. No candidate process was launched because `/tmp/dsh56-runtime-lock` remained owned by other fleet lanes during the serialized attempt window (example owner: `lane=bash-jobs-lifecycle-residual fleet56; pid=64929; acquired_at=2026-11-29T13:15:40.960086Z`); the lane never stole the lock. Runtime result: **blocked-lock-contention** — The exact fresh binaries were hash-verified, but the lane did not acquire /tmp/dsh56-runtime-lock within the serialized runtime attempt window; no dsh/dsh-gui process was launched. This does not weaken the exact-source defect proof because the relevant implementation is byte-identical to the fleet55 residual path. The verdict does not depend on runtime because exact immutable candidate source mechanically proves the routing mismatch and the focused implementation is byte-identical to the fleet55 residual path.

## Artifact and cleanup discipline

Only small logs, JSON, commands, source excerpts, scripts, and runtime screenshots/logs are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched. Temporary runtime state under `/tmp/dsh56-prompt-error-cancel-surface` is removed by the runtime driver.
