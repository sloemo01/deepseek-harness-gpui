# fleet45 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`  
Exact candidate: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T06:24:40.994597Z

## Verdict

**FAIL — one residual fleet44 defect remains at the exact candidate.**

`SCC-1` remains residual: cancellation/stop failure reporting is still not wired to the composer `promptError` toast. The exact candidate contains the oracle-copy port, but the GPUI application never consumes `prompt_error`; it hardcodes the composer toast to `None` and routes cancellation failures into `runtime.error`, which the transcript renders as `Row::Error`.

The live normal-cancellation path is now cleanly validated and passes: a real streaming turn was stopped by clicking the detected square Stop control, the queued user prompt was preserved and consumed as turn 2, and the composer reset to the idle pale send control after cancellation/queued completion. The overall lane remains fail because the failure branch is user-visible wrong.

## Binary and runtime freshness

- manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- manifest candidate: exact match `94dca89161d346718661593dcac0d0b06be36273`
- manifest `built_at`: `2026-11-29T06:01:22.763363+00:00`
- verified at: `2026-11-29T06:21:18.043549Z`
- `dsh` sha256 matched `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`
- `dsh-gpui` sha256 matched `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`
- runtime lock acquired: `2026-11-29T06:21:39.038297Z`
- valid app launch: `2026-11-29T06:21:42.716559Z`
- backend ready: `2026-11-29T06:22:01.860000Z`
- final screenshot: `2026-11-29T06:22:17.448759Z`
- lock released after process-tree kill: `2026-11-29T06:22:19.110590Z`; `/tmp/dsh45-stop-click-cancel-residual` was removed

An earlier same-launch attempt (`invalid-run1-*`) validated queue insertion but aborted before Stop because macOS System Events transiently reported no window while taking the next screenshot. It is retained only as audit evidence and is not used for pass/fail.

## Live valid measurement

Exact action sequence is in `runtime-actions.jsonl`; screenshots are `01-initial.png` through `07-final-ui-reset.png`.

1. The primary prompt was submitted at `2026-11-29T06:22:05.944885Z`.
2. Durable turn 1 started at `2026-11-29T06:22:05.990000Z`.
3. The model stream began at `time0=2026-11-29T06:22:07.534000Z` in the `assistant/message` stream metadata.
4. The queued prompt was submitted and inserted at seq 7, `2026-11-29T06:22:08.284000Z`, while turn 1 was still active.
5. `03-after-queue-submit-streaming.png` showed the saturated square stop control. The PNG detector found the circular control at window-relative center `[1099.5,769.5]`; the click was issued at screen `[1260,960]` at `2026-11-29T06:22:09.020251Z`.
6. `gpui-stderr.log` contains, in order:
   - `composer Stop event received generation=1`
   - `invoking session.cancel generation=1`
   - `session.cancel accepted`
7. Turn 1 ended at seq 10, `2026-11-29T06:22:09.449000Z`, with reason `{kind: aborted, reason: {kind: user}}`; `assistant/message` has `interrupted: true`.
8. The queued message was not dropped: turn 2 started at seq 11 in the same millisecond, seq 12 removed the pending inbox occurrence for normal consumption, seq 14 is the same queued user-message id `c5989424-cd03-4542-b4f2-1fd3eeb5ce77`, and turn 2 completed at seq 17.
9. `05-after-cancel-settle.png`, `06-after-second-stop-or-inert-click.png`, and `07-final-ui-reset.png` are identical and show the idle pale upward-send control rather than the saturated square Stop. The saturated blue detector found zero circular active-stop components in the final screenshot.

Note: `session-analysis.json` corrects the driver analyzer's `queue_remove_seq` post-processing sentinel bug using the explicit seq-12 durable event; the raw event excerpt is authoritative.

## Exact candidate vs oracle

### Stop-button derivation and click dispatch: pass

- Rust `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:179-197` derives `primary_stops` from running/non-subagent/non-sending plus empty-or-blocked, matching oracle `InputBar.tsx:376-384`.
- Rust `input_bar.rs:725-742` emits `InputBarEvent::Stop`; `main.rs:4911` routes it to `stop_composer`, matching oracle `InputBar.tsx:395-398`.
- Runtime proves the real click hit and invoked this path.

### Queue-preserving cancellation chain: pass

Static exact candidate chain:

- `rust/crates/api/session-controller/src/units/u003/session.rs:608-633` object cancellation.
- `rust/crates/api/session-controller/src/units/u002/commands.rs:858-880` host cancellation.
- `rust/crates/api/session-controller/src/units/u002/live.rs:297-301` calls `cancel(CancelCause::User, true)`.
- `rust/crates/core/agent/src/live.rs:980-1008` preserves inbox when `keep_inbox` is true; `live.rs:1549-1557` tests it.

Oracle chain:

- `packages/api/session-controller/src/client/sessions/session.ts:371-388`.
- `packages/api/session-controller/src/commands.ts:523-541` uses `keepInbox: true`.
- `packages/client/ui-conversation/src/client/service.ts:553-558` documents queue preservation and failure surfacing.

Runtime confirms preservation.

### Failure surface: fail — SCC-1 residual

Exact candidate evidence:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:54-75` ports oracle prompt-error copy.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 94dca89... -- rust/apps` has no matches (`static/negative-grep-prompt-error.txt`).
- `rust/apps/dsh-gpui/src/main.rs:13521-13530` maps cancellation failure to `runtime.error = Some(failure)`.
- `main.rs:19048-19049` constructs `InputBarFacts` with `notice: None, toast: None`.
- `main.rs:19261-19262` clones `runtime.error`; `main.rs:19945-19949` appends it as transcript `Row::Error`.

Oracle evidence:

- `InputBar.tsx:71` reads `s.promptError`.
- `InputBar.tsx:131-141` derives writer-held/attachment/generic toast copy.
- `InputBar.tsx:439-447` renders keyed `<Toast>`.
- `apply.ts:262-266` swallows cancellation rejection because `promptError` is the surface.
- `service.ts:553-558` documents queue preservation and `promptError` surfacing.

Fleet44 comparison: the relevant cancellation/input files are unchanged. The fleet44-to-candidate diff in `static/diff-fleet44-to-candidate-main.txt` shows central028/model-picker work in `main.rs`; it does not consume `prompt_error` or alter the failure routing. Classification: **residual**, not fixed and not new.

## Reproduction for SCC-1

1. Start a live ordinary GPUI session turn.
2. Force cancellation failure/rejection at the host/object layer (for example writer-held/session-in-use or an injected cancellation error).
3. Click the composer square Stop control.
4. Oracle expected: transient composer toast uses `promptError` copy; writer-held uses localized session-in-use recovery copy; no shell-created transcript error row.
5. Candidate actual by exact-source routing: failure goes to `runtime.error`, appears as transcript `Row::Error`, and cannot appear as a composer toast because facts always pass `toast: None`.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| check | result |
|---|---:|
| exact binary freshness/hash | pass |
| primary Stop derivation parity | pass-static |
| primary click emits Stop | pass-static+runtime |
| cancel preserves inbox/queue | pass-static+runtime |
| live streaming Stop cancellation | pass |
| live queue preservation after Stop | pass |
| live UI reset after cancellation/queued completion | pass |
| cancellation failure uses promptError toast | **fail — SCC-1** |

## Artifact map

- `result.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `session-analysis.json` — machine-readable verdicts/evidence
- `runtime-actions.jsonl`, `gpui-stderr.log`, `gpui-stdout.log`, `runtime-driver.*` — runtime audit
- `01-initial.png` through `07-final-ui-reset.png` — valid runtime screenshots
- `session-events-excerpt.txt` — durable event excerpt
- `static/` — exact candidate and oracle excerpts, negative grep, fleet44 diff
- `invalid-run1-*` — audit-only first attempt, not pass/fail evidence
- `artifact-hashes.json` — hashes of artifact files

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, or extra worktree was performed. Secrets were not written to artifacts.
