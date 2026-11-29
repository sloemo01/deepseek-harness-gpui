# fleet57 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Immediate prior baseline: fleet56 `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T14:05:20.616168Z

## Verdict

**FAIL — two defects.**

1. **SCC-2 (still residual; unchanged from fleet56; new regression relative to fleet45): live streaming Stop cancellation remains broken end-to-end.** Exact central4265 GPUI still has no `api-session/status` consumer and the `session/control` projection path is not an alternate running-bit relay. The composer remains in its idle pale-send state during real streaming and exposes no saturated square Stop control. `click screen [1258, 960], window-relative [1098, 770], RGB [179, 200, 245], inside pale control=True; pale control bbox [1084, 748, 1115, 779] center [1099.5, 763.6016042780749]`. Turn 1 had no `turn/end` or interrupted assistant event through the final collection 8.526 seconds later; the queued prompt never became a user message and turn 2 never started.
2. **SCC-1 (residual): cancellation failure reporting still bypasses the oracle `promptError` composer toast.** The failure branch writes to `runtime.error` and renders a transcript `Row::Error`; `InputBarFacts.toast` is hardcoded `None`, `rust/apps` has no `prompt_error` consumer, and the routed `RemoteFailure` display is `code: message` rather than oracle `message (code)`.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json`
- manifest candidate: exact match `4265dcaee0524760e053106a80a1dab890e3831f`
- manifest `built_at`: `2026-11-29T13:44:49.602918+00:00`
- verified before launch at: `2026-11-29T13:58:39.590129Z`
- `dsh` sha256 matched `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`, mtime `2026-11-29T13:44:49.457772Z`
- `dsh-gpui` sha256 matched `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60595840`, mtime `2026-11-29T13:44:49.500071Z`
- runtime lock acquired: `2026-11-29T13:58:57.468529Z` at `/tmp/dsh57-runtime-lock` after serialized waiting; no other lane's lock was stolen.
- valid app launch: `2026-11-29T13:58:57.469402Z`
- backend ready detected: `2026-11-29T13:59:14.094951Z`
- final screenshot: `2026-11-29T13:59:28.489490Z`
- lock released: `2026-11-29T13:59:30.135756Z` after process-tree kill; `/tmp/dsh57-stop-click-cancel-residual` was removed after post-run cleanup (`temp-cleanup.json`).
- harness note: an auxiliary same-lane lock wrapper was started during lock contention but never acquired the lock or launched an app; see `runtime-driver-exitcode-analysis.json`. The measurement driver itself acquired the lock atomically before launching `dsh-gpui` and held it for the whole interaction.

## Live measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. Primary prompt submission was logged in `runtime-actions.jsonl`; durable turn 1 started at `2026-11-29T13:59:18.690000Z` (seq 4).
2. `03-after-queue-submit-streaming.png` at `2026-11-29T13:59:19.974391Z` shows live streamed integer output.
3. The queued prompt was submitted and inserted at seq 16, `2026-11-29T13:59:19.584000Z`, while turn 1 was active.
4. In that same streaming screenshot the composer control is a **pale upward-arrow send circle**, not the oracle saturated square Stop control. `stop-control-pixel-analysis.json` reports saturated active-stop circular count `0`.
5. The Stop probe click at `2026-11-29T13:59:20.383926Z` was screen `[1258, 960]`, image/window-relative `[1098, 770]`, RGB `[179, 200, 245]`, inside pale control `True`; pale control evidence: `{'bbox': [1084, 748, 1115, 779], 'center': [1099.5, 763.6016042780749], 'count': 748}`.
6. `04-immediately-after-stop-click.png` at `2026-11-29T13:59:21.475570Z` shows the integer stream advanced after the click. No cancellation occurred.
7. Durable final state: `turn_start_count=1`, `turn_end_count=0`, `assistant_interrupted=False`, `queue_removed=False`, queued `user/message=False`, `turn2_started=False`. Final pre-kill collection was `2026-11-29T13:59:28.910026Z`, about 8.526 seconds after the click.
8. Because turn 1 was never cancelled, queue consumption after Stop and post-cancel UI reset are end-to-end failures/cascades of SCC-2, not independent proven queue-loss defects.

## Static/oracle chain

### Exact central4265 comparison, not copied fleet56 conclusions

- `relevant-fleet56-to-candidate.diff` is empty for all relevant input bar, prompt error, session cancel, manager/control, wire, GPUI main/remote, live-cancel, and composer files; `static-analysis.json` records byte-identical hashes versus fleet56.
- `static/all-rust-diff-names-fleet56-to-candidate.txt` shows no `rust/apps/dsh-gpui` changes at all.
- The post-fleet56 projection-publication change adds the shipped `title` projection, but exact `projection_publication.rs:214-216` states ownership of agent/running facts remains in the wrapped runtime adapter. It is not a running relay.
- Negative exact-commit greps were rerun at central4265: no `api-session/status`/`handle_session_status` consumer under `rust/apps/dsh-gpui/src`, and no `prompt_error` consumer under `rust/apps`.

### Stop derivation and click routing: oracle-shaped but unreachable live

- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` derives `primary_stops` from `facts.running && !facts.subagent && !sending && (empty || facts.blocked)`, matching oracle `InputBar.tsx:376`.
- `input_bar.rs:192-193` derives `interruptible` with the same shape as oracle `InputBar.tsx:383`; `input_bar.rs:1101-1112` renders that independent Stop only when `interruptible` is true.
- `input_bar.rs:640-642` emits `InputBarEvent::Stop`; `main.rs:5082` routes it to `stop_composer`.
- `main.rs:18775-18812` reads `snapshot.running`; `main.rs:18904` places it into `InputBarFacts`; therefore the missing running relay is decisive.

### SCC-2 exact defect mechanism

- Oracle `packages/api/session-controller/src/client/index.ts:127-128` subscribes `api-session/status` and calls `sessions.handleSessionStatus(sessionId, running)`.
- Oracle host `packages/api/session-controller/src/index.ts:210-212` emits that event from `agent/status`.
- Exact candidate `git grep -E 'api-session/status|handle_session_status' 4265dcae... -- rust/apps/dsh-gpui/src` has **no matches** (`static/negative-grep-status-consumer.txt`).
- `main.rs:3330-3460` does open the host `$events` stream, but `main.rs:7087-7152` handles only questions/model/goal/plugin/web/credentials invalidation and has no `api-session/*` branch.
- Exact candidate `rust/apps/dsh-gpui/src/remote.rs:1689-1800` consumes only `session/control` projection frames. `manager.rs:742-762` seeds/applies projection values but never calls `handle_running`; `manager.rs:847-862` implements the receiver, but the app never calls it.
- `manager.rs:573-580` can apply `summary.running` only from list state/materialization; `manager.rs:901-902` starts refresh on connection generation. It is not a live relay for later agent/status transitions.
- fleet45 did have forwarding in `rust/apps/dsh-gpui/src/remote.rs` (`static/fleet45-gpui-status-forwarding.txt`); central4265 did not restore it. Classification: **new regression since fleet45, still residual/unfixed at fleet56 and central4265**.

### Queue preservation backend chain: pass-static

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` cancels through the session remote.
- `commands.rs:852-859` calls `cancel_user_keep_inbox`; `live.rs:268-272` passes `CancelCause::User, true`; `core/agent/live.rs:995-1023` skips inbox clearing when `keep_inbox` is true and cancels active work.
- Oracle `commands.ts:523-542` uses `keepInbox: true`.
- Runtime could not exercise the path because Stop was not exposed/operative.

### SCC-1 failure surface: fail — residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 4265dcae... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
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

Classification: **residual** from fleet45/fleet56. central4265 post-fleet56 Web failed-turn context/error layout, browser timezone prompts, injected-context disclosures, oracle Bash schema, live subagent tool descriptions, rooted sidebar paths, desktop remote status/pairing, sandbox approvals, and session-title projection changes do not consume `api-session/status`, do not consume `prompt_error`, and do not alter this cancellation failure route in `rust/apps/dsh-gpui`.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash/mtime | pass |
| exact central4265 runtime provenance | pass |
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
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log` (ephemeral local token redacted if present), `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt
- `static/` — exact candidate and oracle excerpts, negative greps, fleet45 forwarding comparator, fleet56-to-candidate relevant diffs
- `run-runtime.py`, `run-runtime-prelocked.py`, `lock-wrapper.c`, `generate_static.py`, `analyze_pixels.py`, `finalize.py`, `macgui.py`, `find-window.swift` — validation scripts only under this artifact directory
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
