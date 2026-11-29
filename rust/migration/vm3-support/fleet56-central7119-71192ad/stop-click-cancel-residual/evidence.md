# fleet56 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Immediate prior baseline: fleet55 `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T13:19:18.110609Z

## Verdict

**FAIL — two defects.**

1. **SCC-2 (still residual; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** The GPUI app still has no `api-session/status` consumer and the `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. Clicking the only circular composer control did not cancel: `03-after-queue-submit-streaming.png` shows live integers through the mid-20s, while `04-immediately-after-stop-click.png` visibly advances the stream through integer 56 after the click. Turn 1 had no `turn/end` or interrupted assistant event through the final collection 8.55 seconds later; the queued prompt never became a user message and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None`, `rust/apps` has no `prompt_error` consumer, and the routed `RemoteFailure` display is `code: message` rather than oracle `message (code)`.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`
- manifest candidate: exact match `71192adb8480ad4c6102f808a241edc620829e61`
- manifest `built_at`: `2026-11-29T13:05:31.842708+00:00`
- verified at: `2026-11-29T13:08:11.407266Z`
- `dsh` sha256 matched `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`
- `dsh-gpui` sha256 matched `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`
- sizes matched the manifest; actual binary mtimes were recorded in `binary-verification.json` before launch. As in the fleet55 runtime packaging, manifest mtime is a copy/completion timestamp while exact sha256 is the launch-admission identity.
- runtime is recognizably central7119: durable `request/context` seq11 appears in the session log, a post-fleet55 native model context accounting marker.
- runtime lock acquired: `2026-11-29T13:11:32.608664Z` at `/tmp/dsh56-runtime-lock` after serialized waiting; no other lane's lock was stolen.
- valid app launch: `2026-11-29T13:11:32.609565Z`
- backend ready detected: `2026-11-29T13:11:51.258506Z`
- final screenshot: `2026-11-29T13:12:05.459427Z`
- lock released after process-tree kill; `/tmp/dsh56-stop-click-cancel-residual` was removed.

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt was submitted at `2026-11-29T13:11:55.459045Z`; durable turn 1 started at `2026-11-29T13:11:55.589000Z` (seq 4).
2. `03-after-queue-submit-streaming.png` at `2026-11-29T13:11:56.894048Z` visibly shows live streamed integers through the mid-20s.
3. The queued prompt was submitted and inserted at seq 16, `2026-11-29T13:11:56.483000Z`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports zero saturated active-stop circular components.
5. The click at `2026-11-29T13:11:57.329884Z` was screen `[1258,960]`; subtracting the window origin `[160,190]` gives image/window-relative `[1098,770]`. Pixel analysis places the circular control bbox at `[1084,748,1115,779]`, center `[1099.5,763.60]`; the click RGB was `[179,200,245]`, inside the pale control. Thus the click accurately hit the only rendered circular control.
6. `04-immediately-after-stop-click.png` visibly shows the stream advanced through integer 56 after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=false`, no queue removal, no queued `user/message`, no turn 2. Final pre-kill collection was `2026-11-29T13:12:05.879595Z`, about 8.55 seconds after the click.
8. Because turn 1 was never cancelled, queue consumption after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue-loss defects.

## Static/oracle chain

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1101-1112` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5082` routes it to `stop_composer`.
- `main.rs:18775-18812` reads `snapshot.running`; `main.rs:18904` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 71192adb... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- `main.rs:3330-3460` does open the host `$events` stream, but `main.rs:7087-7152` handles only questions/model/goal/plugin/web/credentials invalidation and has no `api-session/*` branch.
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1689-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `manager.rs:289-295,573-580` can apply `summary.running` only from list state/materialization; `manager.rs:901-902` starts refresh on connection generation. It is not a live relay for later agent/status transitions.
- fleet45 did have forwarding in `rust/apps/dsh-gpui/src/remote.rs` (`static/fleet45-gpui-status-forwarding.txt`); central7119 did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet55 and central7119**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 71192adb... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `session.rs:625-631` correctly stores object-layer `prompt_error` op Stop and `session.rs:137,401` expose it in `SessionSnapshot`; the GPUI app still never consumes it.
- `main.rs:13536-13540` maps cancellation failure to `runtime.error`.
- `main.rs:18925-18926` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:19935-19941` appends it as transcript `Row::Error`.
- `wire.rs:126-129` formats the routed error as `code: message`, reverse of oracle `message (code)`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45/fleet55. The central7119 diff adds request-context accounting, question-reply copy feedback, tests, and a composer debug selector, but no `api-session/status` consumer, prompt-error consumer, or changed cancellation failure route.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash | pass |
| central7119 runtime marker | pass |
| primary Stop derivation parity | pass-static |
| primary click dispatch when `primary_stops` true | pass-static-only |
| `api-session/status` reaches ClientSessions | **fail — SCC-2** |
| alternate running relay in `session/control` | **fail — SCC-2** |
| session.list refresh as live relay | **fail-negative — SCC-2** |
| live streaming Stop control exposure | **fail — SCC-2** |
| live streaming Stop click cancellation | **fail — SCC-2** |
| queue preservation/consumption after Stop | **fail end-to-end cascade — SCC-2** |
| live UI reset after cancellation | **fail end-to-end cascade — SCC-2** |
| backend keep-inbox cancellation chain | pass-static |
| object-layer prompt_error storage | pass-static |
| cancellation failure uses promptError toast | **fail — SCC-1** |
| cancellation failure copy order | **fail — SCC-1** |

## Artifact map

- `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `session-analysis.json`, `static-analysis.json`, `stop-control-pixel-analysis.json` — machine-readable verdicts/evidence
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log` (ephemeral local token redacted), `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator
- `relevant-fleet55-to-candidate.diff`, `relevant-diff-zero-context.txt` — exact post-fleet55 relevant-surface comparison
- `run-runtime.py`, `generate_static.py`, `analyze_pixels.py`, `finalize.py`, `macgui.py`, `find-window.swift` — validation scripts only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
