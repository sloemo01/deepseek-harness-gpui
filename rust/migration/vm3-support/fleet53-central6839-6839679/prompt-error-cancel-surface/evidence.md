# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Exact candidate validated: `6839679c8d6163bd9a392e397c242a1b385b661f` (`git show`/`git grep` against the commit object only; no checkout switch, source edit, commit, push, or PR)
- Candidate commit timestamp: `2026-11-29T02:48:41-08:00`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated/updated: `2026-11-29T11:04:25.306468Z`
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt), [`excerpts/oracle-tests.txt`](excerpts/oracle-tests.txt)

## Verdict

**Fail. Fleet45 defect PE-CANCEL-1 is residual at exact candidate 6839679c.** The object layer still records cancel failures as `SessionSnapshot.prompt_error` with `PromptOperation::Stop`, matching the oracle. The GPUI application still never consumes that field. Production `InputBarFacts` still hardcodes `toast: None`, so the oracle composer toast cannot appear. The cancel completion branch instead writes the failure into `runtime.error`, and the transcript builder appends that state as `Row::Error`. Copy on that actual path is also reversed (`code: message`) relative to the oracle (`message (code)`).

This conclusion is mechanically revalidated at the exact candidate, not copied from fleet45/47/48. Relevant implementation changed since fleet48 — notably the unused `PromptErrorToastMachine` was removed from `prompt_error.rs` and stop tracing was simplified — but no production wiring or routing fix landed. See [`logs/focused-diff-fleet48-to-candidate.log`](logs/focused-diff-fleet48-to-candidate.log).

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:371-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on failure it stores `{ op: 'stop', error }` in `promptError` and marks dirty. Tests at `session.client.spec.ts:918-927`, `1151-1156`, and `1312-1319` pin failure and success behavior.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comment states that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,75-100`: a keyed `Toast` is a body-portaled alert that holds 3000 ms, fades 1000 ms, then calls `onDone`; `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` and disappearance after 4000 ms.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." No transcript row is the oracle surface.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-633` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error }` and marks dirty. `SessionSnapshot` exposes `prompt_error` at line 137 and populates it at line 401.

### Fail: the GPUI app never projects promptError into the composer

Exact-commit grep output is in [`logs/static-grep.log`](logs/static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `6839679c8d6163bd9a392e397c242a1b385b661f`.

Correct copy/helper code exists but is dead for production wiring:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` formats ordinary failures as `message (code)`.
- `rust/crates/client/ui-core/src/states.rs:436-456` has another correct copy helper.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:82` accepts `facts.toast` and `input_bar.rs:787-805` renders it.

No production caller wires these pieces. The production projection at `rust/apps/dsh-gpui/src/main.rs:19082-19083` still says `notice: None, toast: None`.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static row (`input_bar.rs:787-805`). Exact source contains no timer/fade/dismiss logic there, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this remains latent behind the primary unwiring rather than a separately counted user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13691-13704` invokes `session.cancel()`. In the failure branch (`main.rs:13697-13701`) it writes `runtime.error = Some(error.to_string())`. The transcript renderer consumes that state at `main.rs:19956-19962` and pushes `Row::Error`. That is transcript-row routing, the opposite surface from the oracle's transient composer-only publication.

Copy is also wrong on the routed path: `error.to_string()` uses `RemoteFailure` Display, which is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. Oracle copy is `message (code)`.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual**
- fleet47/fleet48 overlap: **residual behavior; implementation churned but no relevant fix**
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure.
  3. Click the composer Stop control.
  4. Oracle expectation: transient composer toast `<message> (<code>)`; no transcript error row.
  5. Candidate exact-source behavior: no composer toast can appear because the app never reads `prompt_error` and always passes `toast: None`; failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness and serialization

Binary verification is in [`logs/binary-verification.json`](logs/binary-verification.json) and the manifest copy in [`logs/build-manifest.snapshot.json`](logs/build-manifest.snapshot.json):

- Manifest path: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`
- Manifest candidate: exact match `6839679c8d6163bd9a392e397c242a1b385b661f`
- Manifest built at: `2026-11-29T10:56:56.692688+00:00`
- `dsh` sha256 matched: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`
- `dsh-gpui` sha256 matched: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`
- Verification time: `2026-11-29T10:59:31.696893Z`

Runtime execution is machine-summarized in [`runtime-summary.json`](runtime-summary.json) and action-timestamped in [`runtime-actions.jsonl`](runtime-actions.jsonl):

- `/tmp/dsh53-runtime-lock` acquired by this lane at `2026-11-29T11:03:44.593344Z` (pid `14191`); no other lane's lock was stolen or removed.
- Exact verified `/Users/devin/dsh-fleet53-runtime/dsh-gpui` launched at `2026-11-29T11:03:44.594280Z`, pid `48165`; backend ready at `2026-11-29T11:04:02.313798Z`.
- Screenshots: `01-initial.png` at `2026-11-29T11:04:08.739869Z`; `02-streaming-before-host-kill.png` at `2026-11-29T11:04:09.997051Z`; `03-immediately-after-failed-stop.png` at `2026-11-29T11:04:11.969624Z`; `04-after-toast-window.png` at `2026-11-29T11:04:16.066234Z`.
- The long prompt did start (`turn_start=1` in [`session-analysis.json`](session-analysis.json)). The driver SIGKILLed only this tree's supervised host child pid `48166` at `2026-11-29T11:04:10.469006Z` and clicked the composer primary-action location at `2026-11-29T11:04:10.621048Z`.
- Visual result: after host failure the transcript showed a large red error row in `03-immediately-after-failed-stop.png`; neither that screenshot nor `04-after-toast-window.png` showed a composer toast. The two post-failure screenshots are byte-identical (sha256 `8866afb77a63db126757ef6bf9b821ec3a6fe66bb697669828b3337fd1a669a8`).
- Runtime caveat: the cancel-specific reproduction is **inconclusive**. The pre-injection screenshot still showed the pale upward send affordance, saturated-blue stop detection found no stop component, and the session log had no `turn/end`; therefore the fallback click cannot be proven to have invoked `session.cancel`. The runtime is corroborating evidence for the `runtime.error` → red transcript-row surface and absence of a toast surface, while exact-candidate source remains the decisive cancel-specific evidence.
- Process tree was killed, lock released at `2026-11-29T11:04:17.304274Z`, driver exit code `0`, and `/tmp/dsh53-prompt-error-cancel-surface` was removed.

## Artifact and cleanup discipline

Only small logs, JSON, commands, source excerpts, scripts, and any runtime screenshots/logs are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched.
