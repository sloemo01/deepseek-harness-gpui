# fleet47 prompt-error-cancel-surface evidence

Lane: `prompt-error-cancel-surface`  
Candidate validated exactly: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation`, central integration `eb495ec39`)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — one residual fleet45 defect**

## Bottom line

The Rust object layer now/or still correctly records cancel business failures as `Session.snapshot().prompt_error` with `op=Stop`, but the GPUI application never consumes that field. Production composer facts hardcode `notice: None` and `toast: None`; the cancel completion handler instead writes the failure into `runtime.error`, whose transcript projection appends a `Row::Error`. This is the inverse of the oracle, where stop failure is published only through `promptError`, announced as a keyed transient composer `Toast` with copy `<message> (<code>)`, and deliberately not surfaced as a transcript error row.

A fresh exact-candidate runtime reproduction forced a cancel transport failure. The app trace proves `session.cancel` failed, yet neither immediately after the click nor after the oracle toast lifetime did a composer toast appear. The transcript viewport was blank even before failure injection in this run, so the screenshot does not independently prove or disprove `Row::Error` painting; the row misrouting is nevertheless direct exact-source evidence.

## Fleet45 overlap classification

Fleet45 defect `PE-CANCEL-1` is **residual**, not fixed and not merely stale.

Mechanical comparison evidence (`logs/fleet45-to-candidate-focused-diff.log`):

- `94dca891...a70f872` changed `rust/apps/dsh-gpui/src/main.rs` substantially overall (376 insertions, 159 deletions), but the focused diff for `notice: None`, `toast: None`, `session.cancel failed`, `runtime.error = Some(failure)`, and `transcript_rows.push(Row::Error` has **no hits**.
- `rust/crates/api/session-controller/src/units/u003/session.rs`, `wire.rs`, `ui-conversation/.../prompt_error.rs`, and `input_bar.rs` have **zero diff** over the relevant files.
- The only relevant movement is line-number drift from unrelated `main.rs` churn.

## Exact oracle references

- `packages/api/session-controller/src/client/sessions/session.ts:371-388` — `cancel()` routes session/subagent cancellation and stores `{ op: 'stop', error }` in `promptError` on failure.
- `packages/api/session-controller/src/client/sessions/session.ts:1066` — `promptError` is exposed in the session snapshot.
- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71` — composer reads `useSession(s => s.promptError)`.
- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:105-141` — keyed transient toast state; ordinary failures use `` `${error.message} (${error.code})` ``.
- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:437-447` — keyed `<Toast>` rendered with `onDone` dismissal.
- `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,75-100` — default 3s hold + 1s fade, body portal, `role="alert"`.
- `packages/client/ui-conversation/src/client/apply.ts:262-265` — stop invocation catches because failure is published through `Session promptError`.
- Oracle behavioral tests: `packages/api/session-controller/tests/session.client.spec.ts:918-927,1151-1156,1312-1319`; `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:2123-2134` (toast is present then gone after 4s).

Exact numbered excerpts are in `excerpts/oracle.txt` and `excerpts/oracle-tests.txt`.

## Exact candidate findings

All Rust paths/line numbers below were read with `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:path`, not the mutable checkout. Excerpts are in `excerpts/rust-candidate.txt`; greps are in `logs/static-grep.log` and `logs/component-wiring-grep.log`.

### Pass: object-layer cancel failure publication

`rust/crates/api/session-controller/src/units/u003/session.rs:608-632`:

- `cancel()` routes to `subagents.interrupt_by_user` for a subagent address or `session.cancel` otherwise.
- On `Err`, it stores `prompt_error = Some(PromptError { op: PromptOperation::Stop, error })` and marks dirty.

This matches the oracle object contract.

### Fail: application never consumes `prompt_error`

Exact-candidate grep under `rust/apps` for `prompt_error`, `promptError`, or `PromptError` returns **zero hits**. Grep outside the defining module finds only re-exports in `rust/crates/client/ui-conversation/src/units/u119c/mod.rs:22-24`; no production caller uses `PromptErrorToastMachine` or `prompt_error_text`.

### Fail: composer toast wiring is hardcoded off

`rust/apps/dsh-gpui/src/main.rs:19204-19205` constructs production composer facts with:

```rust
notice: None,
toast: None,
```

Thus even a correct session snapshot cannot produce a composer toast.

### Fail: cancel failure is routed to runtime/transcript error state

`rust/apps/dsh-gpui/src/main.rs:13797-13805` maps cancel failure to a string and assigns `runtime.error = Some(failure)`. `rust/apps/dsh-gpui/src/main.rs:20101-20106` appends `runtime_error` as:

```rust
transcript_rows.push(Row::Error { seq: 0, text: error });
```

The oracle instead treats stop failure as composer-toast state through `promptError` and catches the invocation at `apply.ts:262-265`.

### Fail: user-visible copy order is wrong on the actual path

`rust/crates/api/session-controller/src/units/u003/wire.rs:126-129` implements `Display` as `code: message`. Since `main.rs:13800` uses `error.to_string()`, the transcript path would show `gateway/internal: Host transport failed...`. The oracle toast copy is `message (code)`. The correct helper exists in `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:57-75` (`format!("{} ({})", error.message, error.code)`) but is dead because no app caller exists.

### Latent fail: native toast lifecycle does not match even if wired

`rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:874-891` renders `facts.toast` as a static inline row. Exact grep finds no hold/fade/dismiss timer logic in that file. This is latent behind the primary unwiring, but it means simply setting `facts.toast` would still not implement the oracle's transient body-portaled 3s+1s toast.

## Runtime evidence

Runtime binary freshness (`binary-verification.json`, `logs/build-manifest.snapshot.json`):

- Manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`
- `candidate_commit`: exactly `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- `built_at`: `2026-11-29T06:54:46.166035+00:00`
- `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0` — matched
- `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d` — matched
- Verified at `2026-11-29T06:59:15.469783Z`

Runtime serialization/timing (`runtime-actions.jsonl`, `runtime-summary.json`):

- Lock `/tmp/dsh47-runtime-lock` acquired by this lane at `2026-11-29T07:01:16.849276Z`; owner written as `lane=prompt-error-cancel-surface`, pid `69105`.
- `dsh-gpui` launched at `2026-11-29T07:01:16.850986Z`, pid `9732`.
- Backend ready at `2026-11-29T07:01:34.482570Z`.
- Initial screenshot `01-initial.png` at `2026-11-29T07:01:38.934989Z`.
- Long-running prompt submitted; session event scan saw `turn_start=1` at `2026-11-29T07:01:39.732021Z`.
- Streaming screenshot `02-streaming-before-host-kill.png` at `2026-11-29T07:01:40.000320Z`.
- Failure injection: SIGKILLed only this process tree's supervised host child pid `9755` at `2026-11-29T07:01:40.454989Z`.
- Clicked the detected Stop control at `2026-11-29T07:01:40.610714Z`.
- `03-immediately-after-failed-stop.png` at `2026-11-29T07:01:41.722531Z`: no composer toast/banner visible.
- `04-after-toast-window.png` at `2026-11-29T07:01:45.793509Z` (after the oracle's 3s hold + 1s fade): no composer toast/banner visible.
- `gpui-stderr.log:8` records: `dsh-gpui stop: session.cancel failed: gateway/internal: Host transport failed: error sending request for url (http://127.0.0.1:50495/api/session/cancel)`.
- Process tree killed, lock released at `2026-11-29T07:01:47.032100Z`; `/tmp/dsh47-prompt-error-cancel-surface` is cleaned; driver exit code `0`.

Runtime caveat: the transcript viewport was already blank in `02-streaming-before-host-kill.png` despite the session event file containing the user/turn events. Consequently the run is strong evidence for “no composer toast” and for execution of the cancel failure path, but not a clean visual test of `Row::Error` painting. The exact source still directly proves the misrouting.

## Reproduction steps for the defect

1. Start a running turn in the GPUI app.
2. Force `session/cancel` or `subagents/interruptByUser` to return a business/transport failure (in this lane: kill only the supervised desktop-host child immediately before pressing Stop).
3. Press Stop.
4. Oracle expectation: a transient composer toast announces `<message> (<code>)`, holds 3s, fades 1s, and no transcript error row is produced.
5. Candidate behavior by exact source + runtime: no composer toast can appear because `prompt_error` is unread and `toast` is hardcoded `None`; the cancel completion handler writes the failure to `runtime.error`, whose transcript projection appends `Row::Error` with `code: message` ordering. In the runtime reproduction no error surface was visible at all because the transcript viewport was independently blank.

## Pass/fail matrix summary

See machine-readable `pass-fail-matrix.json`.

| Check | Result |
|---|---|
| Object-layer cancel failure -> `prompt_error op=Stop` | pass |
| GPUI consumes `prompt_error` | fail — zero apps hits |
| Composer facts carry toast | fail — hardcoded `None` |
| Transient toast lifecycle | fail-latent — static row, no timer/fade/dismiss |
| Cancel failure transcript routing | fail — `runtime.error` -> `Row::Error` |
| Failure copy order | fail — actual path `code: message`, oracle `message (code)` |
| Fleet45 focused routing diff | unchanged/residual |
| Runtime binary freshness | pass |
| Runtime cancel failure surface | fail confirmed for absent composer toast |

## Defect

### PE-CANCEL-1 — residual, major

**Title:** `promptError` composer surface is unwired and cancel failures are misrouted away from the oracle toast surface.

**Classification:** residual from fleet45 `prompt-error-cancel-surface/PE-CANCEL-1`.

**Evidence:** all exact refs above; runtime trace and screenshots in `runtime-summary.json`, `runtime-actions.jsonl`, `03-immediately-after-failed-stop.png`, `04-after-toast-window.png`, `gpui-stderr.log`.
