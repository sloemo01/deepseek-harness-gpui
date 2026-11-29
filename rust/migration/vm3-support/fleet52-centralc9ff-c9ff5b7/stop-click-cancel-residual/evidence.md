# fleet52 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **fail**, 2 open defects.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, candidate exactly `c9ff5b7565c004d124b2c523119c712b01256938`, `built_at` `2026-11-29T09:59:45.796335+00:00`.
- Verified before each launch. The final `binary-verification.json` records the queue-run verification; the no-queue verification is recorded in `runtime-actions-noqueue.jsonl` at `2026-11-29T10:12:55.026358Z`:
  - `/tmp/dshcentralrel-target/release/dsh`, sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58411904, manifest match.
  - `/tmp/dshcentralrel-target/release/dsh-gpui`, sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59335840, manifest match.
  - queue-run verification timestamp `2026-11-29T10:13:45.870797Z` before queue launch at `10:14:32.106628Z`; no-queue verification timestamp `2026-11-29T10:12:55.026358Z` before no-queue launch at `10:13:04.934911Z`.
- Valid runs acquired `/tmp/dsh52-runtime-lock` by atomic mkdir, wrote owner/pid, drove one GUI at a time, killed their process trees, released the lock, and removed `/tmp/dsh52-stop-click-cancel-*`.
- One earlier no-queue attempt was invalidated by a cross-lane lock-owner race before GUI driving. It is not used as product evidence; details are in `runtime-interference.md` and `invalid-noqueue-lock-race/`.
- Exact commands are in `commands.txt`; harness scripts are `run-runtime-noqueue.py`, `run-runtime.py`, `macgui.py`, and `find-window.swift`.

## Live streaming Stop-click result (primary evidence)

No-queue run, exact candidate binary:

- lock acquired `2026-11-29T10:13:04.677015Z`
- GPUI launch `2026-11-29T10:13:04.934911Z`, pid 57900
- backend ready `2026-11-29T10:13:23.618376Z`
- turn/start seq1 event time `2026-11-29T10:13:27.618000Z`
- `nq-02-streaming-before-stop.png` captured `2026-11-29T10:13:31.501689Z`

`nq-02-streaming-before-stop.png` visibly contains streamed numerals 18 through 40. The session excerpt has `request/header` seq6 routed to `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b`; no `turn/end` existed. Therefore the click was made during an unfinished live turn with visible streamed output.

At that exact moment the composer primary was still the pale upward send arrow, not a saturated stop-fill control. The saturated-blue circular detector found zero components at `2026-11-29T10:13:31.931595Z`. The fallback primary-control click at screen `(1258,960)` occurred at `2026-11-29T10:13:31.931731Z`.

Through final collection at `2026-11-29T10:13:42.459420Z`:

- no `turn/end`
- no interrupted assistant event
- no cancellation evidence
- no UI reset
- `nq-02` through `nq-06` screenshots are byte-identical (`sha256 56ce37c81348627c07962352862afb6e0c9557b6c8ba1859a75b36ed6d82ffc8`)

This directly reproduces SCC-2 at exact candidate c9ff5b75.

## Queue evidence

The first clean exact-candidate queue run is preserved under `nim-run1-nonstreaming/` as a negative control. Although the external model had not produced visible assistant output before its click, its durable event log proves queue admission during an unfinished turn:

- turn/start seq1: `2026-11-29T10:09:54.979000Z`
- `STOPTEST QUEUED` inserted into `next-turn` at seq7: `2026-11-29T10:09:55.903000Z`
- no turn/end before or after insertion
- primary-control click: `2026-11-29T10:09:56.671344Z`
- final analysis `2026-11-29T10:10:06.704754Z`: queue never removed, no turn2, no cancellation

The later streaming queue attempt (`runtime-actions.jsonl`, screenshots `01` through `07`) again showed visible numerals and no Stop control. Its second-prompt typing/admission did not occur within the harness window; because the exact same candidate admitted the queued prompt in the first run, that harness miss is not counted as a product defect. Live queue preservation after cancellation remains blocked-cascade: cancellation cannot be invoked while SCC-2 prevents Stop from being presented.

The backend queue-preserving cancel path still mechanically matches the oracle statically:

- candidate `rust/crates/api/session-controller/src/units/u002/commands.rs:837-860` calls `cancel_user_keep_inbox`
- candidate `u002/live.rs:268-271` passes `CancelCause::User, true`
- candidate `rust/crates/core/agent/src/live.rs:995-1023` skips `clear_inbox` when `keep_inbox` is true
- oracle `packages/api/session-controller/src/commands.ts:523-541` calls `agent.cancel({ kind: 'user' }, { keepInbox: true })`

## Static cause of missing Stop

The Rust InputBar shape itself is a close oracle port:

- candidate `input_bar.rs:175-190`: `primary_stops = facts.running && !facts.subagent && !sending && (empty || facts.blocked)`
- candidate `input_bar.rs:635-642`: emits `InputBarEvent::Stop`
- candidate `input_bar.rs:1114-1155`: renders `stop-fill` and installs the click handler
- oracle `InputBar.tsx:376-397`: same `primaryStops` shape and `stopAction` invocation

The missing link is live running state:

- candidate `main.rs:18912-19091` derives `InputBarFacts.running` from `session.snapshot().running`
- candidate `session.rs:389-393` projects `state.running`
- candidate `session.rs:1008-1028` mutates it only in `handle_running`
- candidate `manager.rs:846-861` exposes `handle_session_status`
- candidate `session.rs:1371-1381` handles live `turn/start` only for first-prompt state and never sets `running`
- exact candidate git grep finds no production caller of `handle_session_status`, no production `agent/status` observer wiring, and no `api-session/status` emitter/consumer beyond catalog declarations/tests (`static/candidate-exact-greps.txt`)

Oracle chain:

- `packages/api/session-controller/src/index.ts:210-212` emits `api-session/status` on every `agent/status`
- `packages/api/session-controller/src/client/index.ts:125-129` subscribes and calls `handleSessionStatus`
- `packages/api/session-controller/src/client/sessions/manager.ts:707-710` records the mutation and invokes `session.handleRunning`

A mechanical `git diff 43a8b500..c9ff5b75` over the relevant `main.rs`, `u002/u003` session-controller, and `input_bar.rs` paths is empty; central c9ff5b75 did not remediate this regression.

## Failure-surface defect (SCC-1)

The cancellation failure surface remains an oracle mismatch independent of SCC-2:

- candidate `session.rs:625-631` records object-state `prompt_error` on cancellation failure
- candidate `input_bar.rs:81-82` has `notice`/`toast` facts and `input_bar.rs:787-805` can render `facts.toast`
- candidate `main.rs:19082-19083` hardcodes both to `None`
- candidate `main.rs:13697-13700` instead writes cancellation failure to `runtime.error`
- candidate `main.rs:19956-19960` renders `runtime.error` as transcript `Row::Error`
- exact grep finds no `prompt_error` consumer under `rust/apps`

Oracle expectation:

- `InputBar.tsx:71` reads `session.promptError`
- `InputBar.tsx:131-141` derives toast copy, including writer-held/session-in-use copy
- `InputBar.tsx:439-447` renders keyed `Toast`
- `apply.ts:262-266` swallows cancel rejection because `promptError` is the surface
- `service.ts:553-558` documents queue preservation and promptError failure surfacing

Thus SCC-1 is residual from fleet45, still present at exact c9ff5b75.

## Mock-fixture note

The lane attempted to use a deterministic local OpenAI-compatible stream at `127.0.0.1:49352`. `mock-server.log` contains only server-start lines, while session `request/header` events prove requests used the built-in `nvidia-nim` route. No conclusion relies on the mock. The successful streaming evidence is real NVIDIA-backed streaming.

## Defect classification

1. **SCC-2 — critical**: active ordinary streaming sessions do not expose or honor Stop because live running state never reaches the GPUI session snapshot. Classification: post-fleet45 regression still residual at c9ff5b75; fleet45's live path passed, so this is not copied stale evidence.
2. **SCC-1 — user-visible failure-reporting defect**: cancel failures bypass the InputBar promptError toast and become shell transcript error rows. Classification: residual from fleet45.

See `result.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `static-analysis.json`, screenshots, actions, and session excerpts for machine-readable evidence.
