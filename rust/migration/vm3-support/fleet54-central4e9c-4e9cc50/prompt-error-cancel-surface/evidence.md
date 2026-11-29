# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Exact candidate validated: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (`git show`/`git grep` against the commit object only; no checkout switch, source edit, commit, push, or PR)
- Candidate commit timestamp: `2026-11-29T03:21:25-08:00`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: `2026-11-29T11:40:00Z`
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt)

## Verdict

**Fail. Fleet45/fleet53 defect PE-CANCEL-1 is residual at exact candidate 4e9cc501.** The object layer still records cancel failures as `SessionSnapshot.prompt_error` with `PromptOperation::Stop`, matching the oracle. The GPUI application still never consumes that field. Production `InputBarFacts` still hardcodes `toast: None`, so the oracle composer toast cannot appear. The cancel completion branch instead writes the failure into `runtime.error`, and the transcript builder appends that state as `Row::Error`. Copy on that actual path is also reversed (`code: message`) relative to the oracle (`message (code)`).

This conclusion is mechanically revalidated at exact candidate 4e9cc501, not copied from fleet53. The focused comparison in [`logs/focused-diff-fleet53-to-candidate.log`](logs/focused-diff-fleet53-to-candidate.log) shows `stop_composer` and the session-cancel publication body are byte-identical to fleet53 central6839; `rust/apps` still has zero promptError grep hits. The main.rs diff since fleet53 is unrelated feature churn around session panels/models/etc.; it does not alter this defect surface.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:371-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on failure it stores `{ op: 'stop', error }` in `promptError` and marks dirty. Tests at `session.client.spec.ts:918-927`, `1151-1156`, and `1312-1319` pin failure and success behavior.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comment states that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx`: a keyed `Toast` is a body-portaled alert that holds/fades then calls `onDone`; `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` and disappearance after 4000 ms.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." No transcript row is the oracle surface.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-633` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error }` and marks dirty. `SessionSnapshot` exposes `prompt_error` at line 137 and populates it at line 401.

### Fail: the GPUI app never projects promptError into the composer

Exact-commit grep output is in [`logs/static-grep.log`](logs/static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`.

Correct copy/helper code exists but is dead for production wiring:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` formats ordinary failures as `message (code)`.
- `rust/crates/client/ui-core/src/states.rs:439-456` has another correct copy helper.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:82` accepts `facts.toast` and `input_bar.rs:787-805` renders it.

No production caller wires these pieces. The production projection at `rust/apps/dsh-gpui/src/main.rs:18965-18966` still says `notice: None, toast: None`.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static row (`input_bar.rs:787-805`). Exact source contains no timer/fade/dismiss logic there, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this remains latent behind the primary unwiring rather than a separately counted user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13574-13588` invokes `session.cancel()`. In the failure branch (`main.rs:13580-13584`) it writes `runtime.error = Some(error.to_string())`. The transcript renderer consumes that state at `main.rs:19957-19963` and pushes `Row::Error`. That is transcript-row routing, the opposite surface from the oracle's transient composer-only publication.

Copy is also wrong on the routed path: `error.to_string()` uses `RemoteFailure` Display, which is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. Oracle copy is `message (code)`.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual**
- fleet53 overlap: **residual; byte-identical relevant implementation, shifted line numbers only**
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure.
  3. Click the composer Stop control.
  4. Oracle expectation: transient composer toast `<message> (<code>)`; no transcript error row.
  5. Candidate exact-source behavior: no composer toast can appear because the app never reads `prompt_error` and always passes `toast: None`; failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness and serialization

Binary verification is in [`logs/binary-verification.json`](logs/binary-verification.json) and the manifest copy in [`logs/build-manifest.snapshot.json`](logs/build-manifest.snapshot.json):

- Manifest path: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`
- Manifest candidate: exact match `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- Manifest built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256 matched: `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`
- `dsh-gpui` sha256 matched: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`
- Verification time: `2026-11-29T11:35:59.494831Z`

Runtime execution is machine-summarized in [`runtime-summary.json`](runtime-summary.json) and action-timestamped in [`runtime-actions.jsonl`](runtime-actions.jsonl):

- `/tmp/dsh54-runtime-lock` acquired by this lane at `2026-11-29T11:38:37.249491Z` (driver pid `46174`); no other lane's lock was stolen or removed.
- Exact verified `/Users/devin/dsh-fleet54-runtime/dsh-gpui` launched at `2026-11-29T11:38:37.251174Z`, app pid `14515`; backend ready at `2026-11-29T11:38:56.927086Z`.
- Screenshots: `01-initial.png` at `2026-11-29T11:39:00.799487Z`; `02-streaming-before-host-kill.png` at `2026-11-29T11:39:01.952102Z`; `03-immediately-after-failed-stop.png` at `2026-11-29T11:39:03.732026Z`; `04-after-toast-window.png` at `2026-11-29T11:39:07.802422Z`.
- The long prompt did start (`turn_start=1` in [`session-analysis.json`](session-analysis.json)). The driver SIGKILLed only this tree's supervised host child pid `14528` at `2026-11-29T11:39:02.466856Z` and clicked the composer primary-action fallback location at `2026-11-29T11:39:02.622522Z`.
- Visual result: after host failure the transcript showed a large red error row in `03-immediately-after-failed-stop.png`; neither that screenshot nor `04-after-toast-window.png` showed a composer toast. The two post-failure screenshots are byte-identical (sha256 `339523d937c0daa108784c22b0c4dade01af3816af9df9293e1e3f711791077d`).
- Runtime caveat: the cancel-specific reproduction is **inconclusive**. The pre-injection screenshot still showed the pale upward send affordance, saturated-blue stop detection found no stop component, the session log had no `turn/end`, and no cancel trace line existed; therefore the fallback click cannot be proven to have invoked `session.cancel`. The red row is dominated by host startup/transport diagnostics rather than a proven cancel failure. Runtime is corroborating evidence for the `runtime.error` → red transcript-row surface and absence of a toast surface, while exact-candidate source remains the decisive cancel-specific evidence.
- Process tree was killed, lock released at `2026-11-29T11:39:09.034593Z`, driver exit code `0`, and `/tmp/dsh54-prompt-error-cancel-surface` was removed.

## Artifact and cleanup discipline

Only small logs, JSON, commands, source excerpts, scripts, and runtime screenshots/logs are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched.
