# fleet53 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T11:11:49.448812Z

## Verdict

**FAIL — two defects.**

1. **SCC-2 (new since fleet45): live streaming Stop cancellation is broken end-to-end.** The GPUI app has no `api-session/status` consumer, so `ClientSessions` never receives the running bit. The composer therefore remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. Clicking the only circular composer control did not cancel: turn 1 had no `turn/end` or interrupted assistant event through the final collection 10.991 seconds later, the queued prompt never became a user message, and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None` and `rust/apps` has no `prompt_error` consumer.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`
- manifest candidate: exact match `6839679c8d6163bd9a392e397c242a1b385b661f`
- manifest `built_at`: `2026-11-29T10:56:56.692688+00:00`
- verified at: `2026-11-29T11:01:36.259829Z`
- `dsh` sha256 matched `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`
- `dsh-gpui` sha256 matched `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`
- runtime lock acquired: `2026-11-29T11:05:39.701201Z` at `/tmp/dsh53-runtime-lock`
- valid app launch: `2026-11-29T11:05:39.702328Z`
- backend ready: `2026-11-29T11:05:55.312631Z`
- final screenshot: `2026-11-29T11:06:10.940443Z`
- lock released after process-tree kill; `/tmp/dsh53-stop-click-cancel-residual` was removed. Another lane acquired the shared lock only after release.

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt submitted at `2026-11-29T11:05:59.705021Z`; durable turn 1 started at `2026-11-29T11:05:59.739000Z` (seq 1).
2. `03-after-queue-submit-streaming.png` at `2026-11-29T11:06:01.197575Z` visibly shows streamed integers 1 through 16, so this was a live streaming turn.
3. The queued prompt was submitted and inserted at seq 12, `2026-11-29T11:06:00.792000Z`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports zero saturated active-stop circular components.
5. The click at `2026-11-29T11:06:01.625404Z` was screen `[1258,960]`; subtracting the window origin `[160,190]` gives image/window-relative `[1098,770]`. Pixel analysis places the circular control bbox at `[1084,748,1115,779]`, center `[1099.5,763.5]`; the click RGB was `[179,200,245]`, inside the pale control. Thus the click accurately hit the only rendered circular control.
6. `04-immediately-after-stop-click.png` shows the stream progressed to integers in the 25-47 range after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=false`, no queue removal, no queued `user/message`, no turn 2. Final collection was `2026-11-29T11:06:12.616374Z`, about 10.991 seconds after the click.
8. Because turn 1 was never cancelled, queue preservation after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue defects.

## Static/oracle chain

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5233` routes it to `stop_composer`.
- `main.rs:18914-18933` reads `session.snapshot().running`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 6839679c... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1678-1768` consumes only `session/control` projection frames. `rust/crates/api/session-controller/src/units/u003/manager.rs:847-861` implements the receiver, but the app never calls it.
- fleet45 did have this forwarding in `rust/apps/dsh-gpui/src/remote.rs:1831-1840`; central6839 removed it in the large remote/session-control rewrite. Classification: **new regression since fleet45**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:837-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 6839679c... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `main.rs:13697-13700` maps cancellation failure to `runtime.error`.
- `main.rs:19082-19083` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:19300-19304` clones `runtime.error`; `main.rs:19956-19960` appends it as transcript `Row::Error`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and failure surfacing.

Classification: **residual** from fleet45. The central6839 rewrite moved line numbers and broadly changed the files, but the decisive failure route is unchanged.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash | pass |
| primary Stop derivation parity | pass-static |
| primary click dispatch when `primary_stops` true | pass-static-only |
| `api-session/status` reaches ClientSessions | **fail — SCC-2** |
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
- `static/` — exact candidate and oracle excerpts, negative greps, focused fleet45 diff
- `generate-static.py`, `run-runtime.py`, `generate-report.py`, `macgui.py` — validation scripts copied/generated only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
