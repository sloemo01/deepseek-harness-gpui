# fleet60 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Immediate prior complete baseline: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T15:29:49.611471Z

## Verdict

**FAIL — three defects.**

1. **SCC-2 (still residual; cancellation surface unchanged from fleet58; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** Exact centrald6e2 GPUI still has no `api-session/status` consumer and the `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. `click screen [1258, 960], window-relative [1098, 770], RGB [179, 200, 245], inside pale control=True; pale control bbox [1084, 748, 1115, 779] center [1099.5, 763.6016042780749]`. Turn 1 had no `turn/end` or interrupted assistant event through the final collection 9.025 seconds later; the queued prompt never became a user message and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None`, `rust/apps` has no `prompt_error` consumer, and the routed `RemoteFailure` display is `code: message` rather than oracle `message (code)`.
3. **SCC-3 (residual/stale from fleet58): live profile-model request failures remain susceptible to masking as `INVALID_RETRY_POLICY`.** `ProfileModel` correctly supplies the flat resolved policy shape promised by the core contract, but `llm-retry` reparses it as unresolved provider configuration whose top level cannot contain `initialDelayMs`; exact-source composition makes any request error that reaches the hook susceptible to masking as `retryPolicy: unknown key "initialDelayMs"` instead of preserving the original failure.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`
- manifest candidate: exact match `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- manifest `built_at`: `2026-11-29T15:20:18.665153+00:00`
- verified before launch at: `2026-11-29T15:22:47.873130Z`
- `dsh` sha256 matched `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size `62089168`, mtime `2026-11-29T15:20:18.515532Z`
- `dsh-gpui` sha256 matched `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size `60899936`, mtime `2026-11-29T15:20:18.576134Z`
- runtime lock acquired: `2026-11-29T15:23:32.746173Z` at `/tmp/dsh60-runtime-lock` after serialized waiting; no other lane's lock was stolen.
- valid app launch: `2026-11-29T15:23:32.747182Z`
- backend ready detected: `2026-11-29T15:23:50.348171Z`
- final screenshot: `2026-11-29T15:24:04.887417Z`
- lock released: `2026-11-29T15:24:06.576886Z` after process-tree kill; `/tmp/dsh60-stop-click-cancel-residual` was removed after post-run cleanup (`temp-cleanup.json`).

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt submission was logged in `runtime-actions.jsonl`; durable turn 1 started at `2026-11-29T15:23:54.488000Z` (seq 4).
2. `03-after-queue-submit-streaming.png` at `2026-11-29T15:23:55.875327Z` shows live streamed integer output.
3. The queued prompt was submitted and inserted at seq 16, `2026-11-29T15:23:55.556000Z`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports saturated active-stop circular count `0`.
5. The Stop probe click at `2026-11-29T15:23:56.322945Z` was screen `[1258, 960]`, image/window-relative `[1098, 770]`, RGB `[179, 200, 245]`, inside pale control `True`; pale control evidence: `{'bbox': [1084, 748, 1115, 779], 'center': [1099.5, 763.6016042780749], 'count': 748}`.
6. `04-immediately-after-stop-click.png` at `2026-11-29T15:23:57.462804Z` shows the integer stream advanced after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=False`, `queue_removed=False`, queued `user/message=False`, `turn2_started=False`. Final pre-kill collection was `2026-11-29T15:24:05.348294Z`, about 9.025 seconds after the click.
8. Because turn 1 was never cancelled, queue consumption after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue-loss defects.

## Adjacent profile-model failure surface

No separate fleet60 credential/auth probe is claimed in this lane. SCC-3 is an exact-source deterministic failure-routing defect: `composer.rs:2466` composes `ProfileModel`; `profile_model.rs:104-106` supplies the resolved flat retry policy promised by the core contract; `llm-retry` reparses that value as unresolved provider config whose top level rejects `initialDelayMs`. The valid Stop measurement instead seeds `llm.value.defaultModel` to `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b` and uses the NVIDIA key without writing it to artifacts.

## Static/oracle chain

### Exact centrald6e2 comparison, not copied fleet58 conclusions

- `relevant-fleet58-to-candidate.diff` is nonempty because centrald6e2 changes `main.rs` and `composer.rs` for the post-fleet58 permission/runtime-context, Browser storage, provider-model, terminal ownership/settings, time-context, Account/Appearance, workspace-review, login-shell, and docs work; `static/main-relevant-diff-token-scan.json` mechanically reports **zero** added/removed lines touching `api-session`, `handle_session_status`, `prompt_error`, `promptError`, `stop_composer`, `InputBarEvent::Stop`, `snapshot.running`, `toast: None`, `notice: None`, `Row::Error`, or `runtime.error`.
- `static-analysis.json` records byte-identical input bar, prompt-error, session-cancel, manager/control, wire, remote, live-cancel, and core-cancel files versus fleet58; only `main.rs` and `composer.rs` changed, outside this lane's cancellation surface.
- Exact `projection_publication.rs:214-216` states ownership of agent/running facts remains in the wrapped runtime adapter. The projection plane is not a running relay.
- Negative exact-commit greps were rerun at centrald6e2: no `api-session/status`/`handle_session_status` consumer under `rust/apps/dsh-gpui/src`, and no `prompt_error` consumer under `rust/apps`.

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1101-1112` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5133` routes it to `stop_composer`.
- `main.rs:19002-19042` reads `snapshot.running`; `main.rs:19155-19181` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' d6e23593... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- `main.rs:3379-3509` does open the host `$events` stream, but `main.rs:7139-7212` handles only questions/model/goal/plugin/web/credentials invalidation and has no `api-session/*` branch.
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1678-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `manager.rs:573-580` can apply `summary.running` only from list state/materialization; `manager.rs:901-902` starts refresh on connection generation. It is not a live relay for later agent/status transitions.
- fleet45 did have forwarding in `rust/apps/dsh-gpui/src/remote.rs` (`static/fleet45-gpui-status-forwarding.txt`); centrald6e2 did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet58 and centrald6e2**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' d6e23593... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `session.rs:625-631` correctly stores object-layer `prompt_error` op Stop and `session.rs:137,401` expose it in `SessionSnapshot`; the GPUI app still never consumes it.
- `main.rs:13604-13618` maps cancellation failure to `runtime.error`.
- `main.rs:19172-19173` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:20185-20191` appends it as transcript `Row::Error`.
- `wire.rs:126-129` formats the routed error as `code: message`, reverse of oracle `message (code)`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45/fleet58. centrald6e2 post-fleet58 permission/runtime-context, Browser storage, provider-model, terminal ownership/settings, time-context system-reminder, Account indicator, Appearance cards, workspace review controls/preview sizing, login-shell ordering, and docs work do not consume `api-session/status`, do not consume `prompt_error`, and do not alter this cancellation failure route in `rust/apps/dsh-gpui`.

### SCC-3 profile-model failure surface: fail — residual/stale

Exact candidate evidence:

- `rust/crates/core/agent-loop/src/contracts.rs:707-709` documents `PreparedModel::retry_policy` as the **resolved** request-error retry policy.
- `rust/crates/api/session-controller/src/units/u002/composer/profile_model.rs:104-106` serializes `call.retry_policy` directly.
- `rust/crates/llm/llm/src/units/u085b/retry_policy.rs:96-121` serializes resolved policies with flat `initialDelayMs`, `maxDelayMs`, and `jitterRatio` fields.
- `rust/crates/llm/llm-retry/src/units/u089a/mod.rs:199-203` passes that hook value to `resolve_retry_policy_json`.
- `rust/crates/llm/llm/src/units/u085b/retry_policy.rs:241` permits only `mode`, `maxRetries`, `retryableCodes`, and `backoff` at the unresolved-config top level; `:461-468` enforces that key set, so the resolved flat `initialDelayMs` key fails as unknown.
- Oracle `packages/core/agent/src/runtime-types.ts:385-390` types the hook payload as `ResolvedRetryPolicy`; oracle `packages/llm/llm-retry/src/index.ts:191-224` consumes `policy.mode`, `retryableCodes`, `maxRetries`, and `maxDelayMs` directly with no config reparse.

Classification: **residual/stale from fleet58**. The profile-model/retry-shape files are byte-identical to fleet58 central725e, while exact candidate `composer.rs:2466` still composes the path. The composed exact-source path proves the user-visible consequence once any request error reaches the hook.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash/mtime | pass |
| exact centrald6e2 runtime provenance | pass |
| primary Stop derivation parity | pass-static |
| primary click dispatch when `primary_stops` true | pass-static-only |
| `api-session/status` reaches ClientSessions | **fail — SCC-2** |
| alternate running relay in `session/control` | **fail — SCC-2** |
| session.list refresh as live relay | **fail-negative — SCC-2** |
| live streaming Stop control exposure | **fail — SCC-2** |
| live streaming Stop click cancellation | **fail — SCC-2** |
| queue preservation/consumption after Stop | **fail end-to-end cascade — SCC-2** |
| live UI reset after cancellation | **fail end-to-end cascade — SCC-2** |
| profile-model failure keeps original failure/resolved retry behavior | **fail — SCC-3** |
| backend keep-inbox cancellation chain | pass-static |
| object-layer prompt_error storage | pass-static |
| cancellation failure uses promptError toast | **fail — SCC-1** |
| cancellation failure copy order | **fail — SCC-1** |

## Artifact map

- `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `session-analysis.json`, `static-analysis.json`, `stop-control-pixel-analysis.json` — machine-readable verdicts/evidence
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log` (ephemeral local token redacted if present), `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator, fleet58-to-candidate relevant diffs
- `run-runtime.py`, `generate_static.py`, `analyze_pixels.py`, `finalize.py`, `macgui.py`, `find-window.swift` — validation scripts only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
