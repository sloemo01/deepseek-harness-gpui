# fleet51 prompt-error-cancel-surface evidence

Lane: `prompt-error-cancel-surface`  
Exact candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`Group native General settings and enable scrollbar dragging`, committed `2026-11-29 01:19:42 -0800`)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated validation artifacts only under this lane directory; no product source was edited.

## Verdict

**FAIL — fleet45 `PE-CANCEL-1` is still residual at exact candidate 43a8b500.**

The object-layer session correctly records `prompt_error` with op `Stop` when cancellation fails, and Rust helper code exists that can format the oracle toast copy. However the GPUI application never reads `prompt_error`/`promptError`, hardcodes the composer toast input to `None`, writes cancellation failure text into `runtime.error`, and projects `runtime.error` as a transcript `Row::Error`. Generic failure text is also in reverse oracle order (`code: message` rather than `message (code)`).

This is not copied forward from fleet45: `main.rs` and `session.rs` changed since fleet50, so the exact candidate was re-grepped, re-diffed, and line-level source was extracted again. The same bad routing edges remain.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`
- Manifest candidate: exact match `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- Manifest `built_at`: `2026-11-29T09:24:01.185045+00:00`
- Binary verification time: `2026-11-29T09:35:48.121598Z`
- `dsh` sha256 matched `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`
- `dsh-gpui` sha256 matched `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`
- Runtime lock acquired: `2026-11-29T09:36:13.793174Z` by this lane, pid `86480`
- App launch: `2026-11-29T09:36:13.794180Z`, process `91081`
- Backend ready: `2026-11-29T09:36:29.430146Z`
- Screenshots: `01` `09:36:32.710182Z`, `02` `09:36:33.705710Z`, `03` `09:36:35.358965Z`, `04` `09:36:39.408716Z`
- Process tree killed, temp profile removed, and lock released: `2026-11-29T09:36:40.645204Z`

## Runtime measurement result

The exact fresh binary launched and a real turn started. The runtime measurement is **inconclusive for the specific cancel-RPC failure branch**:

1. `02-streaming-before-host-kill.png` shows active numeric output but the lower-right composer control is the pale upward-send affordance, not an enabled square Stop control. The saturated-stop detector found no component.
2. The supervised `desktop-host` child was killed at `2026-11-29T09:36:34.118553Z` to force transport failure.
3. The fallback click at `(1258,960)` / `2026-11-29T09:36:34.273994Z` therefore landed on the pale/disabled send control rather than a stop control. Durable session events have no `turn/end` and no interrupted assistant message; no `session.cancel` invocation is proven.
4. `03-immediately-after-failed-stop.png` and `04-after-toast-window.png` are identical. They show red host/backend failure text painted in the transcript viewport and no composer toast. Because the cancel invocation is not proven, this is only general evidence that `runtime.error`-style transcript painting is visible; it is not used as proof of the cancel-specific defect.
5. The missing/inert Stop control during an active ordinary turn is an adjacent stop-click lane concern, not counted as a prompt-error-routing defect here.

Static exact-source routing is direct and decisive even though the runtime failure injection did not reach `session.cancel`.

## Exact candidate vs oracle

### Partial pass: object layer records promptError

- Candidate `rust/crates/api/session-controller/src/units/u003/session.rs:608-632` calls either `subagents.interrupt_by_user` or `session.cancel`; on `Err` it stores `PromptError { op: PromptOperation::Stop, error }` and marks the object dirty.
- Oracle `packages/api/session-controller/src/client/sessions/session.ts:371-388` has the same contract.
- Oracle tests `packages/api/session-controller/tests/session.client.spec.ts:918-927` and `1151-1156` pin op=stop failure publication; `1312-1319` pins no promptError after successful cancel.

### Fail: GPUI never consumes promptError

- Exact `git grep -E 'prompt_error|promptError|PromptError' 43a8b500... -- rust/apps` exits 1 with no hits (`logs/static-grep.log`).
- Correct formatting helpers exist but are inert: `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` and `rust/crates/client/ui-core/src/states.rs:439-456` implement writer-held, attachment, and generic `message (code)` copy.
- Oracle `InputBar.tsx:71` reads `session.promptError`; `InputBar.tsx:123-141` derives the transient toast copy; `InputBar.tsx:437-447` renders the keyed `Toast`.

### Fail: composer toast input is hardcoded absent

- Candidate `rust/apps/dsh-gpui/src/main.rs:19082-19083` constructs `InputBarFacts` with `notice: None, toast: None`.
- `InputBarFacts` has a toast slot at `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:81-82`, and the renderer paints `facts.toast` at `input_bar.rs:787-804`; the app never supplies it.
- Oracle `Toast.tsx:7-20,46-60` implements a 3s hold plus 1s fade and `onDone`; the candidate renderer is only a static row. Since no owner ever supplies or clears the toast, the user-visible oracle transient surface cannot appear.
- Oracle UI test `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` in an alert and disappearance after 4s.

### Fail: cancellation failure is routed to transcript rows

- Candidate `rust/apps/dsh-gpui/src/main.rs:13691-13704` (`stop_composer`) awaits `session.cancel()` and, on error, writes `runtime.error = Some(error.to_string())`.
- Candidate `main.rs:19956-19961` appends `runtime_error` as transcript `Row::Error`.
- Oracle `packages/client/ui-conversation/src/client/apply.ts:262-265` intentionally swallows the cancellation rejection because `Session.promptError` is the user surface; it does not create a transcript row.
- Oracle `packages/client/ui-conversation/src/client/service.ts:553-558` and `session.ts:371-375` document queue-preserving cancellation with failures landing in promptError.

### Fail: diagnostic copy order is reversed

- Candidate `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129` implements `Display` as `code: message`; `stop_composer` uses `error.to_string()`.
- Oracle `InputBar.tsx:138-140` renders generic failures as `${error.message} (${error.code})`.
- The correct Rust helper `prompt_error.rs:73` already formats `message (code)`, but no production caller uses it.

## Fleet overlap / staleness classification

`PE-CANCEL-1` classification: **residual** across fleet45/fleet47/fleet48/fleet50 evidence.

Mechanical revalidation at exact candidate:

- fleet45, fleet48, fleet50, and candidate all have zero `prompt_error`/`promptError` hits under `rust/apps`.
- All have an InputBarFacts `toast: None` edge (candidate line 19083).
- All route cancel failure into `runtime.error` (fleet45 via failure variable line 13529; fleet48 line 13805; fleet50 direct line 13520; candidate direct line 13699).
- All project `runtime.error` as transcript `Row::Error` (candidate line 19957).
- `wire.rs`, `prompt_error.rs`, `input_bar.rs`, and `ui-core/states.rs` blobs are byte-identical between fleet50 and candidate; `main.rs` and `session.rs` changed, so exact candidate source was inspected rather than relying on byte equality.
- The focused fleet50-to-candidate diff contains no alteration of the bad routing edges (`logs/fleet50-to-candidate-focused-diff.log`).

## Reproduction of PE-CANCEL-1

1. Open a live ordinary GPUI session and start a turn.
2. Cause `session.cancel` or `subagents.interruptByUser` to return a business or transport failure (for example writer-held/session-in-use or injected host cancellation failure).
3. Invoke the composer Stop action while the turn is active.
4. Oracle expected: transient composer toast/banner; writer-held uses localized session-in-use copy, attachment failures use product recovery copy, and other failures use `message (code)`. No shell-created transcript error row.
5. Candidate actual by exact-source routing: composer toast cannot appear because `prompt_error` is unread and `InputBarFacts.toast` is always `None`; the failure is stringified as `code: message`, assigned to `runtime.error`, and rendered in the transcript as `Row::Error`.

## Artifact map

- `result.json` — machine-readable lane result and defect record
- `pass-fail-matrix.json` — check-level matrix
- `static-analysis.json`, `logs/static-grep.log`, `logs/regression-pattern-matrix.json`, `logs/fleet50-to-candidate-focused-diff.log` — exact-source mechanical evidence
- `excerpts/rust-candidate.txt`, `excerpts/oracle.txt` — small exact source/oracle excerpts with line numbers
- `binary-verification.json`, `logs/build-manifest.snapshot.json` — freshness evidence
- `runtime-actions.jsonl`, `runtime-summary.json`, `gpui-stderr.log`, `gpui-stdout.log`, screenshots `01`-`04` — runtime audit
- `run-runtime.py`, `macgui.py`, `find-window.swift`, `commands.log` — exact measurement method/commands

No commit, push, PR, branch switch, cargo build, dependency install, extra worktree, or product-source edit was performed. Secret values were not written to artifacts.
