# fleet55 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Immediate prior baseline: fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T12:29:23.087509Z

## Verdict

**FAIL — two defects.**

1. **SCC-2 (still residual; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** The GPUI app still has no `api-session/status` consumer and the post-fleet53 `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. Clicking the only circular composer control did not cancel: after-click screenshots advanced to integer 38, turn 1 had no `turn/end` or interrupted assistant event through the final collection 9.46 seconds later, the queued prompt never became a user message, and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None` and `rust/apps` has no `prompt_error` consumer.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`
- manifest candidate: exact match `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- manifest `built_at`: `2026-11-29T12:16:25.255056+00:00`
- verified at: `2026-11-29T12:20:28.654837Z`
- `dsh` sha256 matched `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`
- `dsh-gpui` sha256 matched `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`
- sizes matched the manifest; binary mtimes were recorded in `binary-verification.json` before launch
- runtime lock acquired: `2026-11-29T12:23:09.940032Z` at `/tmp/dsh55-runtime-lock`
- valid app launch: `2026-11-29T12:23:09.941246Z`
- backend ready: `2026-11-29T12:23:29.139785Z`
- final screenshot: `2026-11-29T12:23:44.437633Z`
- lock released after process-tree kill; `/tmp/dsh55-stop-click-cancel-residual` was removed. Other lanes acquired the shared lock only before/after this serialized measurement.

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt was submitted at `2026-11-29T12:23:33.573599Z`; durable turn 1 started at `2026-11-29T12:23:33.697000Z` (seq 4).
2. `03-after-queue-submit-streaming.png` at `2026-11-29T12:23:35.003320Z` visibly shows streamed integers through 27, so this was a live streaming turn.
3. The queued prompt was submitted and inserted at seq 15, `2026-11-29T12:23:34.606000Z`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports zero saturated active-stop circular components.
5. The click at `2026-11-29T12:23:35.442009Z` was screen `[1258,960]`; subtracting the window origin `[160,190]` gives image/window-relative `[1098,770]`. Pixel analysis places the circular control bbox at `[1084, 748, 1115, 779]`, center `[1099.5, 763.5785340314136]`; the click RGB was `[179, 200, 245]`, inside the pale control. Thus the click accurately hit the only rendered circular control.
6. `04-immediately-after-stop-click.png` and `05-after-cancel-settle.png` show the stream progressed to integers around 16-38 after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=false`, no queue removal, no queued `user/message`, no turn 2. Final collection was `2026-11-29T12:23:44.901597Z`, about 9.46 seconds after the click.
8. Because turn 1 was never cancelled, queue preservation after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue defects.

## Static/oracle chain

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1100-1111` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5080` routes it to `stop_composer`.
- `main.rs:18770-18831` reads `snapshot.running`; `main.rs:18899` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 973e2052... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1678-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `main.rs:7077-7150` handles `$events` for questions/model/goal/plugin/web/credentials invalidation, with no `api-session/*` branch.
- `manager.rs:573-580` can apply `summary.running` only during `refresh_list`; `manager.rs:901-902` starts that refresh when a connection generation is installed. It is not a live relay for later agent/status transitions.
- fleet45 did have this forwarding in `rust/apps/dsh-gpui/src/remote.rs:1831-1840` (`static/fleet45-gpui-status-forwarding.txt`); central6839 removed it in the large remote/session-control rewrite and central973e did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet54 and central973e**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 973e2052... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `main.rs:13531-13535` maps cancellation failure to `runtime.error`.
- `main.rs:18920-18921` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:19912-19917` appends it as transcript `Row::Error`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45/fleet53/fleet54. The central973e rewrite changed unrelated browser/settings/question surfaces, but the decisive failure route is unchanged.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash | pass |
| primary Stop derivation parity | pass-static |
| primary click dispatch when `primary_stops` true | pass-static-only |
| `api-session/status` reaches ClientSessions | **fail — SCC-2** |
| alternate running relay in `session/control` | **fail — SCC-2** |
| session.list refresh as live relay | **fail-negative — SCC-2** |
| live streaming Stop control exposure | **fail — SCC-2** |
| live streaming Stop click cancellation | **fail — SCC-2** |
| queue preservation after Stop | **fail end-to-end cascade — SCC-2** |
| live UI reset after cancellation | **fail end-to-end cascade — SCC-2** |
| backend keep-inbox cancellation chain | pass-static |
| cancellation failure uses promptError toast | **fail — SCC-1** |

## Artifact map

- `result.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `session-analysis.json`, `static-analysis.json`, `stop-control-pixel-analysis.json` — machine-readable verdicts/evidence
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log`, `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator
- `run-runtime.py`, `generate-report.py`, `macgui.py`, `find-window.swift` — validation scripts copied/generated only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
