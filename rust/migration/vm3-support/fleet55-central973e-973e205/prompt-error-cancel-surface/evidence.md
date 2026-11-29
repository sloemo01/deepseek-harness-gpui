# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Exact candidate validated: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`git show`/`git grep` against the commit object only; no checkout switch, source edit, commit, push, or PR)
- Candidate commit timestamp: `2026-11-29T04:09:52-08:00` (`Render answered Ask questions in a separate native reply bubble`)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`rust-exact-excerpts.txt`](rust-exact-excerpts.txt), [`oracle-excerpts.txt`](oracle-excerpts.txt)
- Exact commands: [`commands.log`](commands.log)

## Verdict

**Fail. Fleet45/fleet54 defect PE-CANCEL-1 remains residual at exact candidate 973e2052.** The object layer correctly records cancel failures as `SessionSnapshot.prompt_error` with `PromptOperation::Stop`, matching the oracle. The GPUI application still never consumes that field. Production `InputBarFacts` still hardcodes `toast: None`, so the oracle composer toast cannot appear. The cancel completion branch instead writes the failure into `runtime.error`, and the transcript builder appends that state as `Row::Error`. Copy on that actual path is also reversed (`code: message`) relative to the oracle (`message (code)`).

This is mechanically revalidated at exact candidate 973e2052, not copied from fleet54. [`focused-diff-fleet54-to-973e.log`](focused-diff-fleet54-to-973e.log) shows `stop_composer` and the session-cancel publication body are byte-identical to fleet54 central4e9c; the copy-helper files and wire display implementation are whole-file byte-identical. The main.rs diff since fleet54 is unrelated feature churn around the newer candidate surfaces; it does not alter this defect surface. Exact-commit grep under `rust/apps` still has zero `prompt_error`/`PromptError`/`promptError` hits.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:371-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on failure it stores `{ op: 'stop', error }` in `promptError` and marks dirty. Tests at `session.client.spec.ts:918-927`, `1151-1156`, and `1312-1319` pin failure and success behavior.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comment states that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,75-100`: a keyed `Toast` is a body-portaled alert that holds/fades then calls `onDone`; `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` and disappearance after 4000 ms.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." No transcript row is the oracle surface.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-633` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error }` and marks dirty. `SessionSnapshot` exposes `prompt_error` at line 137 and populates it at line 401.

### Fail: the GPUI app never projects promptError into the composer

Exact-commit grep output is in [`static-grep.log`](static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `973e20525b92dc7cd03d9f693c4dac30531dc9eb`.

Correct copy/helper code exists but is dead for production wiring:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` formats ordinary failures as `message (code)`.
- `rust/crates/client/ui-core/src/states.rs:439-456` has another correct copy helper.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:787-805` renders `facts.toast` when supplied.

[`helper-use-grep.log`](helper-use-grep.log) shows `prompt_error_text`, `prompt_error_toast_text`, and `PromptErrorSurface` are referenced only by exports, tests, and migration evidence—not by `rust/apps` production wiring. The production projection at `rust/apps/dsh-gpui/src/main.rs:18920-18921` still says `notice: None, toast: None`.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static row (`input_bar.rs:787-805`). Exact source contains no timer/fade/dismiss logic there, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this remains latent behind the primary unwiring rather than a separately counted user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13525-13538` invokes `session.cancel()`. In the failure branch (`main.rs:13531-13534`) it writes `runtime.error = Some(error.to_string())`. The transcript renderer consumes that state at `main.rs:19240-19258` and appends `Row::Error` at `main.rs:19912-19918`. That is transcript-row routing, the opposite surface from the oracle's transient composer-only publication.

Copy is also wrong on the routed path: `error.to_string()` uses `RemoteFailure` Display, which is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. Oracle copy is `message (code)`.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual**
- fleet54 overlap: **residual; byte-identical relevant implementation**
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure.
  3. Click the composer Stop control.
  4. Oracle expectation: transient composer toast `<message> (<code>)`; no transcript error row.
  5. Candidate exact-source behavior: no composer toast can appear because the app never reads `prompt_error` and always passes `toast: None`; failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness and serialization

Binary verification is in [`binary-verification.json`](binary-verification.json):

- Manifest path: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`
- Manifest candidate: exact match `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- Manifest built at: `2026-11-29T12:16:25.255056+00:00`
- `dsh` sha256 matched: `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`
- `dsh-gpui` sha256 matched: `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`
- Verification time: `2026-11-29T12:17:43.884812Z`

Runtime driver [`run-runtime.py`](run-runtime.py) was started at `2026-11-29T12:17:43.837501Z` with `NVIDIA_NIM_API_KEY` present. It verified exact binary hashes before any launch and uses atomic `mkdir /tmp/dsh55-runtime-lock` acquisition; it never steals or removes another lane's lock. Runtime execution is machine-summarized in [`runtime-summary.json`](runtime-summary.json) and action-timestamped in [`runtime-actions.jsonl`](runtime-actions.jsonl):

- `/tmp/dsh55-runtime-lock` was already occupied when the driver started. The driver waited without stealing or removing another lane's lock, then acquired it atomically at `2026-11-29T12:22:38.774147Z` (owner pid `42632`).
- Exact verified `/Users/devin/dsh-fleet55-runtime/dsh-gpui` launched at `2026-11-29T12:22:38.775324Z`, app pid `80973`; backend ready at `2026-11-29T12:22:56.922860Z`.
- Screenshots: `01-initial.png` at `2026-11-29T12:23:00.843368Z`; `02-streaming-before-host-kill.png` at `2026-11-29T12:23:01.941102Z`; `03-immediately-after-failed-stop.png` at `2026-11-29T12:23:03.683517Z`; `04-after-toast-window.png` at `2026-11-29T12:23:08.687112Z`.
- The long prompt did start (`turn_start=1` in [`session-analysis.json`](session-analysis.json)). The driver SIGKILLed only this tree's supervised host child pid `81010` at `2026-11-29T12:23:02.415764Z` and clicked the composer primary-action fallback location at `2026-11-29T12:23:02.572515Z`.
- Visual result: after host failure the transcript showed a large red error row in `03-immediately-after-failed-stop.png`; neither that screenshot nor `04-after-toast-window.png` showed a composer toast. The two post-failure screenshots are byte-identical (sha256 `e02385f375cd0218761fa4fc1c7a66fae5e7961e1ba8d3dfae03f724b43fc2b7`). The candidate's newer live permission preset chip (`Workspace Write`) is visible in the composer, confirming this is the 973e2052 runtime rather than a fleet54 screenshot.
- Runtime caveat: the cancel-specific reproduction is **inconclusive**. The pre-injection screenshot still showed the pale upward send affordance, saturated-blue stop detection found no stop component, the session log had no `turn/end`, and no cancel trace line existed; therefore the fallback click cannot be proven to have invoked `session.cancel`. The red row is dominated by host startup/transport diagnostics rather than a proven cancel failure. Runtime is corroborating evidence for the `runtime.error` → red transcript-row surface and absence of a toast surface, while exact-candidate source remains the decisive cancel-specific evidence.
- Process tree was killed, lock released at `2026-11-29T12:23:09.936579Z`, driver exit code `0`, and `/tmp/dsh55-prompt-error-cancel-surface` was removed.

## Artifact and cleanup discipline

Only small logs, JSON, commands, source excerpts, scripts, and runtime screenshots/logs (if the serialized runtime is reached) are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched.
