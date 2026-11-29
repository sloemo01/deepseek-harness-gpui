# stop-click-cancel-residual — fleet50 central2af

Candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Status: **fail**; defects: **2** (`SCC-1` residual, `SCC-2` new/post-fleet47 regression).

## Runtime freshness and serialization

- Manifest initially absent; polling evidence is in `manifest-poll.jsonl`.
- Exact fleet50 manifest appeared for `2af33fae601a4cfcadca2582fa313f4737286564`; current verification in `binary-verification.json` matches both binary sha256/size values. Manifest `built_at`: `2026-11-29T08:54:13.563823+00:00`.
- GUI launch: `2026-11-29T08:56:40.240249Z` pid `88180`; backend ready `2026-11-29T08:57:00.474492Z`.
- Screenshots: before stream `2026-11-29T08:57:05.796230Z`, streaming `2026-11-29T08:57:08.880578Z`, after attempted queue `2026-11-29T08:57:10.336775Z`, after click attempts `2026-11-29T08:57:27.476249Z`.
- Runtime lock was acquired/released by the driver; kill tree and release are logged in `runtime-actions.jsonl`. The first run was interrupted after the product Stop surface never appeared. No plaintext secrets are in artifacts.

## Live evidence for SCC-2 (new regression)

`02-streaming-before-queue.png` shows a partial assistant transcript (integers 21–43) while `session-events-excerpt.txt` has `turn/start` seq 1 and no `turn/end`. Thus the turn was still in flight. In that same screenshot the composer primary is the pale disabled up-arrow **Send** control, not the oracle-required active square **Stop**. `blue_detection_before_stop` recorded `circular=[]`; `02`, `03`, and `04` are byte-identical.

Static exact-candidate comparison explains this runtime observation:

- Prior runtime-working commit `a70f8725f89a66a9ba425bb05e98adaf4003fe28` decoded `api-session/status` and called `sessions.handle_session_status` in `rust/apps/dsh-gpui/src/remote.rs:1831-1840` (`static/prior-a70-remote-status-wiring.txt`).
- Exact candidate `remote.rs` has no `api-session/status` branch. Its replacement control loop (`remote.rs:1715-1800`) only decodes `SessionControlFrame` and calls `sessions.handle_control_frame` (`static/candidate-remote-control-stream.txt`).
- Exact candidate `manager.rs:743-760` applies projection baselines/changes only; it never updates `Session.running`. The remaining `handle_session_status` implementation (`manager.rs:847-861`, forwarded by `service.rs:628-630`) has no `rust/apps` caller (`static/candidate-manager-control-and-orphaned-status.txt`).
- Oracle `packages/api/session-controller/src/index.ts:210-212` emits `api-session/status` on every agent status transition; oracle client `client/index.ts:127-129` subscribes and calls `handleSessionStatus`. Oracle `InputBar.tsx:72,376-397` then requires `session.running` to turn the primary circular control into Stop.

Consequence: the live Stop click path cannot even be initiated. Normal cancellation, queue preservation, and UI reset are therefore runtime-unreachable at this candidate. The first harness's queued-message click was also below the docked composer, so queue preservation is **inconclusive**, not failed; the Stop absence itself is independently valid product evidence because it is present before any queue interaction.

## SCC-1 (residual fleet45 defect)

Cancellation failure reporting remains misrouted:

- `session.rs:625-631` writes cancellation failure to object-state `prompt_error`.
- `input_bar.rs:787-805` can render `facts.toast`, but `main.rs:18843-18844` hardcodes `notice: None, toast: None`.
- `main.rs:13518-13520` writes cancellation failure into `runtime.error`; `main.rs:19745-19749` renders that as transcript `Row::Error`.
- `static-analysis.json` records zero `prompt_error` consumers under `rust/apps`.
- Oracle `InputBar.tsx:71,131-141,437-447`, `apply.ts:262-266`, and `session.ts:371-388` publish failure through `promptError` and a composer Toast.

## Correct static cancellation semantics

The exact candidate does mechanically contain the ordinary cancellation implementation: primary-stop formula/event (`input_bar.rs:175-196,640-641`), `InputBarEvent::Stop` routing (`main.rs:5068`), keep-inbox cancellation (`commands.rs:837-860`, `live.rs:268-272`, `agent/live.rs:995-1023`), and failure-state `prompt_error` recording (`session.rs:608-633`). These static positives do not overcome the two user-visible defects above.

## Files

Machine-readable result: `result.json`; matrix: `pass-fail-matrix.json`; runtime detail: `runtime-summary.json`; raw actions: `runtime-actions.jsonl`; session analysis/events: `session-analysis.json`, `session-events-excerpt.txt`; static extraction: `static-analysis.json`, `static/`; exact commands: `commands.txt`. The copied `invalid-run1/` tree preserves the same first-run artifacts before the harness coordinate patch; canonical top-level files are retained as limited-valid SCC-2 evidence.
