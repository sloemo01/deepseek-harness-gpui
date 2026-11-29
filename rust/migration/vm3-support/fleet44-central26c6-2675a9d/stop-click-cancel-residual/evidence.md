# fleet44 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
TypeScript oracle HEAD inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T05:37:29.237662Z

## Verdict

**FAIL — one residual fleet40 defect remains at the exact candidate.**

`SCC-1` is still present: cancellation/stop failure reporting is not wired to the composer `promptError` toast. The candidate contains a nearly exact Rust port of the oracle prompt-error copy, but the GPUI shell never consumes it. It hardcodes the composer toast to `None` and instead writes cancellation failure text into `runtime.error`, which is appended as a permanent transcript `Row::Error`.

Runtime cancellation, queue preservation, and UI reset could not be established as a clean live measurement because of fleet lock interference (details below). The failure verdict does **not** depend on that inconclusive runtime run; it is direct exact-source routing evidence at the candidate commit.

## Binary freshness

`/Users/devin/dsh-fleet44-runtime/build-manifest.json` was present, exact-commit, and fresh. Both hashes matched before launch; see `binary-verification.json`.

- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- `dsh` sha256: `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`
- `dsh-gpui` sha256: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`
- first runtime launch attempt: approximately `2026-11-29T05:26-05:31Z` (invalid timing measurement)
- second launch attempt: `2026-11-29T05:33:11Z` (aborted/contaminated)
- audit screenshot mtimes: `2026-11-28T21:31-21:33` local, corresponding to the same UTC window on this host clock

## Exact candidate vs oracle

### Stop-button derivation: static pass

Rust exact candidate:

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:179-197` derives `primary_stops = running && !subagent && !sending && (empty || blocked)` and interruptibility.
- `input_bar.rs:725-742` emits `InputBarEvent::Stop` when `primary_stops` is true.
- `input_bar.rs:1194-1264` renders the independent stop control and primary control.

Oracle:

- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376-384` has the same primary-stop derivation.
- `InputBar.tsx:395-398` invokes `stopAction` when `primaryStops`.
- `InputBar.tsx:548-556` renders the independent stop button.

This portion mechanically matches in the respects relevant to this lane.

### Queue-preserving cancellation chain: static pass

Rust exact candidate:

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` exposes object-level `cancel()` and records `promptError` when the result is an error.
- `rust/crates/api/session-controller/src/units/u002/commands.rs:858-880` accepts host cancellation by calling `cancel_user_keep_inbox()`.
- `rust/crates/api/session-controller/src/units/u002/live.rs:297-301` calls `agent.cancel(CancelCause::User, true)`.
- `rust/crates/core/agent/src/live.rs:980-1008` implements `keep_inbox`; it only clears inbox when `keep_inbox` is false and then cancels active work.
- `rust/crates/core/agent/src/live.rs:1549-1557` contains `cancel_with_keep_inbox_preserves_pending_work`.

Oracle:

- `packages/api/session-controller/src/client/sessions/session.ts:371-388` routes object cancellation and writes `promptError` on failure.
- `packages/api/session-controller/src/commands.ts:523-541` calls host cancellation with `keepInbox: true`.
- `packages/client/ui-conversation/src/client/service.ts:553-558` explicitly documents queue preservation and failure surfacing through `promptError`.

The queue-preserving object/host/core chain is mechanically present.

### Failure surface: static fail — SCC-1 residual

Rust exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:54-75` ports the oracle toast text logic, including `session/writer-held` special copy.
- `git grep -E 'prompt_error|promptError' 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 -- rust/apps` produced no application consumer.
- `rust/apps/dsh-gpui/src/main.rs:13360-13369` maps a failed/unaccepted `session.cancel()` outcome to `runtime.error = Some(failure)`.
- `rust/apps/dsh-gpui/src/main.rs:18887-18888` constructs `InputBarFacts` with `notice: None, toast: None`.
- `rust/apps/dsh-gpui/src/main.rs:19779-19783` converts `runtime.error` into transcript `Row::Error`.
- `input_bar.rs:874-892` contains a toast renderer, but because facts always pass `toast: None`, it cannot display cancellation failure.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:124-141` computes the toast copy (`sessionInUse`, attachment-invalid special cases, otherwise `message (code)`).
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the intended surface.
- `service.ts:553-558` says failures land in `promptError` while the queue is preserved.

Classification: **residual**, not new and not fixed. The wave/central work added or retained the prompt-error port, but the application still does not wire it.

## Runtime attempts and why they are not valid pass evidence

### Run 1 — invalid timing

The fresh binary launched and connected to the real NVIDIA NIM provider. Durable session events show:

- turn 1 started at event time `1795930264683` and completed at `1795930269204`;
- the second prompt was inserted only at `1795930270962`, after turn 1 completed;
- turn 2 then started and completed normally;
- no cancellation/interruption event exists.

Therefore this run did not test queueing behind a live turn, did not click Stop during a live turn, and cannot validate UI reset after cancellation. The model also abbreviated the requested number list despite the prompt. Raw decompressed events are retained in `session-events-invalid-timing-run1.jsonl`; summary is `session-analysis.json`.

### Run 2 — contaminated/aborted

The driver acquired `/tmp/dsh44-runtime-lock` at `2026-11-29T05:33:11.082573Z` and launched `dsh-gpui` pid `52858`. While the backend was still booting and before relying on GUI measurement, foreign lanes acquired the same lock (`commands-catalog-residual`, then `streaming-autoscroll-residual`). This violates runtime serialization. This lane killed only its own app/process tree and did not remove the foreign lock. See `runtime-interference.log`.

Because lock ownership was lost, all screenshots from this attempt are audit-only. They are renamed `invalid-*.png` and are **not** pass/fail evidence.

## Pass/fail matrix

| check | result | evidence |
|---|---:|---|
| exact binary freshness/hash | pass | `binary-verification.json` |
| primary Stop derivation parity | pass-static | Rust `input_bar.rs:179-197`; oracle `InputBar.tsx:376-384` |
| primary click emits Stop | pass-static | Rust `input_bar.rs:725-742`; oracle `InputBar.tsx:395-398` |
| cancel preserves inbox/queue | pass-static | Rust session/commands/live/agent refs above |
| cancellation failure toast surface | **fail** | SCC-1 exact routing evidence |
| live streaming Stop cancellation | inconclusive-runtime-blocked | run1 invalid timing; run2 lock contamination |
| live queue preservation | inconclusive-runtime-blocked | no valid live measurement |
| live UI reset after cancellation | inconclusive-runtime-blocked | no valid live measurement |

## Reproduction for SCC-1

1. Start a live ordinary GPUI session turn.
2. Force cancellation failure/rejection at the host/object layer (for example a writer-held/session-in-use condition or an injected cancellation error).
3. Click the composer Stop control.
4. Oracle expected result: the transient composer toast appears with prompt-error copy; a writer-held failure uses the localized session-in-use text; no shell-created permanent transcript error row appears.
5. Candidate actual routing: `runtime.error` receives the failure and the transcript appends `Row::Error`; the composer toast is always `None` because the shell never populates it.

## Artifact map

- `result.json` — machine-readable verdict and matrix
- `evidence.md` — this file
- `static/` — exact candidate/oracle excerpts
- `binary-verification.json` — manifest/hash verification
- `commands.txt` — exact command/script record
- `runtime-actions.jsonl`, `gpui-stderr.log`, `runtime-interference.log` — runtime audit logs
- `invalid-*.png` — contaminated/invalid runtime audit screenshots only
- `session-analysis.json`, `session-events-excerpt.txt`, `session-events-invalid-timing-run1.jsonl` — invalid-timing run audit
- `artifact-hashes.json` — hashes of small artifact files

No product source was edited. No commit/push/PR/branch switch/cargo build/dependency install/worktree was performed.
