# fleet58 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Immediate prior baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T14:44:07.733167Z

## Verdict

**FAIL — three defects.**

1. **SCC-2 (still residual; cancellation surface unchanged from fleet57; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** Exact central725e GPUI still has no `api-session/status` consumer and the `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. `click screen [1258, 960], window-relative [1098, 770], RGB [179, 200, 245], inside pale control=True; pale control bbox [1084, 748, 1115, 779] center [1099.5, 763.6016042780749]`. Turn 1 had no `turn/end` or interrupted assistant event through the final collection 8.6 seconds later; the queued prompt never became a user message and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None`, `rust/apps` has no `prompt_error` consumer, and the routed `RemoteFailure` display is `code: message` rather than oracle `message (code)`.
3. **SCC-3 (new at central725e): live profile-model request failures are masked as `INVALID_RETRY_POLICY`.** The new `ProfileModel` correctly supplies the flat resolved policy shape promised by the core contract, but `llm-retry` reparses it as unresolved provider configuration whose top level cannot contain `initialDelayMs`; preserved missing-credential and AUTH probes both end with `retryPolicy: unknown key "initialDelayMs"` instead of the original failure.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`
- manifest candidate: exact match `725e33f29b3c3e336fa9aade145c7de68d95701b`
- manifest `built_at`: `2026-11-29T14:26:27.184922+00:00`
- verified before launch at: `2026-11-29T14:37:01.716201Z`
- `dsh` sha256 matched `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size `62089632`, mtime `2026-11-29T14:26:26.971022Z`
- `dsh-gpui` sha256 matched `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size `60798768`, mtime `2026-11-29T14:26:27.045220Z`
- runtime lock acquired: `2026-11-29T14:37:44.667304Z` at `/tmp/dsh58-runtime-lock` after serialized waiting; no other lane's lock was stolen.
- valid app launch: `2026-11-29T14:37:44.668066Z`
- backend ready detected: `2026-11-29T14:38:02.282537Z`
- final screenshot: `2026-11-29T14:38:17.663110Z`
- lock released: `2026-11-29T14:38:19.354758Z` after process-tree kill; `/tmp/dsh58-stop-click-cancel-residual` was removed after post-run cleanup (`temp-cleanup.json`).

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt submission was logged in `runtime-actions.jsonl`; durable turn 1 started at `2026-11-29T14:38:06.174000Z` (seq 4).
2. `03-after-queue-submit-streaming.png` at `2026-11-29T14:38:09.061248Z` shows live streamed integer output.
3. The queued prompt was submitted and inserted at seq 16, `2026-11-29T14:38:08.098000Z`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports saturated active-stop circular count `0`.
5. The Stop probe click at `2026-11-29T14:38:09.507758Z` was screen `[1258, 960]`, image/window-relative `[1098, 770]`, RGB `[179, 200, 245]`, inside pale control `True`; pale control evidence: `{'bbox': [1084, 748, 1115, 779], 'center': [1099.5, 763.6016042780749], 'count': 748}`.
6. `04-immediately-after-stop-click.png` at `2026-11-29T14:38:10.602233Z` shows the integer stream advanced after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=False`, `queue_removed=False`, queued `user/message=False`, `turn2_started=False`. Final pre-kill collection was `2026-11-29T14:38:18.107850Z`, about 8.6 seconds after the click.
8. Because turn 1 was never cancelled, queue consumption after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue-loss defects.

## Adjacent profile-model failure probes

Before the valid NVIDIA measurement, two small probes isolated the new profile-model failure surface; both are preserved because the main measurement overwrites its own runtime files:

- `missing-credential-retry-policy-probe/`: no valid DeepSeek credential; durable `assistant/attempt` seq14 is `MISSING_CREDENTIAL`, while `turn/end` seq16 is `INVALID_RETRY_POLICY` / `retryPolicy: unknown key "initialDelayMs"`.
- `auth-retry-policy-probe/`: the injected DeepSeek key was rejected with HTTP 401; durable `assistant/attempt` seq14 is `AUTH`, while `turn/end` seq16 is the same masking `INVALID_RETRY_POLICY`.

These probes are not cancellation evidence. They are retained because central725e's new live profile-model path is part of the candidate delta and directly affects failure behavior. The valid Stop measurement below instead seeds `llm.value.defaultModel` to `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b`, matching the fleet57 route, and uses the NVIDIA key without writing it to artifacts.

## Static/oracle chain

### Exact central725e comparison, not copied fleet57 conclusions

- `relevant-fleet57-to-candidate.diff` is nonempty because central725e adds incremental transcript/browser work in `main.rs` and profile-model/workspace/tool-ordering work in `composer.rs`; `static/main-relevant-diff-token-scan.json` mechanically reports **zero** added/removed lines touching `api-session`, `handle_session_status`, `prompt_error`, `promptError`, `stop_composer`, `InputBarEvent::Stop`, `snapshot.running`, `toast: None`, `notice: None`, `Row::Error`, or `runtime.error`.
- `static-analysis.json` records byte-identical input bar, prompt-error, session-cancel, manager/control, wire, remote, live-cancel, and core-cancel files versus fleet57; only `main.rs` and `composer.rs` changed, outside this lane's cancellation surface.
- Exact `projection_publication.rs:214-216` states ownership of agent/running facts remains in the wrapped runtime adapter. The projection plane is not a running relay.
- Negative exact-commit greps were rerun at central725e: no `api-session/status`/`handle_session_status` consumer under `rust/apps/dsh-gpui/src`, and no `prompt_error` consumer under `rust/apps`.

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1101-1112` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5113` routes it to `stop_composer`.
- `main.rs:18955-19005` reads `snapshot.running`; `main.rs:19083` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 725e33f2... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- `main.rs:3359-3509` does open the host `$events` stream, but `main.rs:7119-7192` handles only questions/model/goal/plugin/web/credentials invalidation and has no `api-session/*` branch.
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1689-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `manager.rs:573-580` can apply `summary.running` only from list state/materialization; `manager.rs:901-902` starts refresh on connection generation. It is not a live relay for later agent/status transitions.
- fleet45 did have forwarding in `rust/apps/dsh-gpui/src/remote.rs` (`static/fleet45-gpui-status-forwarding.txt`); central725e did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet57 and central725e**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 725e33f2... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `session.rs:625-631` correctly stores object-layer `prompt_error` op Stop and `session.rs:137,401` expose it in `SessionSnapshot`; the GPUI app still never consumes it.
- `main.rs:13590-13593` maps cancellation failure to `runtime.error`.
- `main.rs:19123-19124` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:20136-20141` appends it as transcript `Row::Error`.
- `wire.rs:126-129` formats the routed error as `code: message`, reverse of oracle `message (code)`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45/fleet57. central725e post-fleet57 live profile model/session turns, standalone Web permission plane, workspace pending approvals, worker tool metadata, reduced idle redraws, incremental transcript updates, workspace-change turns, changed-file cards/diffs, Think disclosure, worker auth readiness, oracle tool ordering, and WebKit sidebar work do not consume `api-session/status`, do not consume `prompt_error`, and do not alter this cancellation failure route in `rust/apps/dsh-gpui`.

### SCC-3 profile-model failure surface: fail — new

Exact candidate evidence:

- `rust/crates/core/agent-loop/src/contracts.rs:707-709` documents `PreparedModel::retry_policy` as the **resolved** request-error retry policy.
- `rust/crates/api/session-controller/src/units/u002/composer/profile_model.rs:104-106` serializes `call.retry_policy` directly.
- `rust/crates/llm/llm/src/units/u085b/retry_policy.rs:96-121` serializes resolved policies with flat `initialDelayMs`, `maxDelayMs`, and `jitterRatio` fields.
- `rust/crates/llm/llm-retry/src/units/u089a/mod.rs:199-203` passes that hook value to `resolve_retry_policy_json`.
- `rust/crates/llm/llm/src/units/u085b/retry_policy.rs:241` permits only `mode`, `maxRetries`, `retryableCodes`, and `backoff` at the unresolved-config top level; `:461-468` enforces that key set, so the resolved flat `initialDelayMs` key fails as unknown.
- Oracle `packages/core/agent/src/runtime-types.ts:385-390` types the hook payload as `ResolvedRetryPolicy`; oracle `packages/llm/llm-retry/src/index.ts:191-224` consumes `policy.mode`, `retryableCodes`, `maxRetries`, and `maxDelayMs` directly with no config reparse.

Classification: **new at central725e** because the post-fleet57 live profile-model path newly supplies the resolved runtime policy into this hook. The two preserved probes prove the user-visible consequence exactly.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash/mtime | pass |
| exact central725e runtime provenance | pass |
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
- `session-events-excerpt.txt` — durable event excerpt; `missing-credential-retry-policy-probe/` and `auth-retry-policy-probe/` — preserved small probes for SCC-3
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator, fleet57-to-candidate relevant diffs
- `run-runtime.py`, `generate_static.py`, `analyze_pixels.py`, `finalize.py`, `macgui.py`, `find-window.swift` — validation scripts only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
