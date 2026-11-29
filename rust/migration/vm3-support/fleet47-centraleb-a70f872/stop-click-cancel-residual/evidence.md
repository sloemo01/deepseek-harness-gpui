# fleet47 stop-click-cancel-residual evidence

Lane: `stop-click-cancel-residual`
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
TypeScript oracle inspected at: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged since fleet45)
Baseline: fleet45-central028-94dca89 stop-click-cancel-residual (fleet46 killed early; fleet45 is the complete baseline)

## Static verdict (exact candidate source)

`SCC-1` is **residual** at a70f8725, unchanged in mechanism since fleet45:

- Cancellation-chain files (`input_bar.rs`, `prompt_error.rs`, session-controller `session.rs`/`commands.rs`/`live.rs`, core agent `live.rs`) are byte-identical to the fleet45 candidate — `git diff 94dca89...a70f872 -- those files` is empty (`static/diff-fleet45-to-candidate-inputbar.txt`, 0 lines).
- `rust/apps/dsh-gpui/src/main.rs` (`cancel_active_session`, exact-candidate lines 13797-13811) still routes cancellation failure to `runtime.error = Some(failure)` — see `static/candidate-main-facts.txt`.
- `main.rs` InputBarFacts construction (lines 19204-19205) still hardcodes `notice: None, toast: None` — see `static/candidate-main-facts.txt`.
- `git grep -E 'prompt_error|promptError|PromptErrorToastMachine' a70f8725... -- rust/apps` has zero matches: the GPUI app never consumes the ported prompt-error copy (`static/grep-prompt-error.txt`, `static-analysis.json`).
- The main.rs diff fleet45→fleet47 candidate contains no cancellation/stop/prompt-error changes (`static/diff-fleet45-to-candidate-main.txt`, 26 hunks; grep for cancel/stop_composer/prompt_error shows only unrelated `open_toast` struct moves).

Oracle evidence (unchanged since fleet45): `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71` reads `s.promptError`; lines 124-141 derive and re-announce toast copy; `apply.ts:264` comments "Stop failure is published through Session promptError"; `service.ts` cancel() docs require failures to land in promptError; `commands.ts:540` uses `keepInbox: true` (queue preservation). See `static/oracle-excerpts.txt`.

## Runtime (live streaming Stop click) — see runtime section below once measurements land

PENDING-AT-DRAFT-TIME

## Reproduction for SCC-1 (unchanged from fleet45)

1. Start a live ordinary GPUI session turn.
2. Force cancellation failure/rejection at the host/object layer (writer-held/session-in-use or injected cancellation error).
3. Click the composer square Stop control.
4. Oracle expected: transient composer toast uses `promptError` copy; writer-held uses localized session-in-use recovery copy; no shell-created transcript error row.
5. Candidate actual by exact-source routing: failure goes to `runtime.error`, renders as transcript `Row::Error`, and cannot appear as composer toast because facts always pass `toast: None`.

## Defect classification vs fleet45

| defect | fleet45 | fleet47 @ a70f8725 |
|---|---|---|
| SCC-1 cancellation-failure promptError toast missing | residual (fail) | **residual** — identical mechanism, files unchanged |
| live streaming Stop click cancellation | pass | pending runtime |
| queue preservation after stop | pass | pending runtime |
| UI reset after cancellation | pass | pending runtime |
